//! A room with a workbench: the player, the bench, and a container that is linked to it, for the game and the port.

use std::{
    collections::BTreeMap,
    ffi::{c_char, c_void},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Forms, condition::Condition};
use f4_gameplay::{
    crafting::tags::Tags,
    inventory::{Particulars, Stack},
};
use f4_oracle::game::Game;
use f4_ui::menus::workbench::Kind;

use glam::Vec2;

use super::{
    Address,
    border::{name_at, pick},
    c_text, call,
    loaded::{Loaded, form_of_number},
    locked, log,
    player::{Both, IS_AT_POWER_ARMOR, mixed, with_player},
    read, text_at, write, zeros,
};

/// The numbers by which the game finds who takes part. Each is also the place among all handles.
pub const PLAYER: u32 = 1;
pub const BENCH: u32 = 2;
pub const CHEST: u32 = 3;

/// Where references have what they are one of, what they have in them, and their extra data.
const BASE: usize = 0xe0;
const INVENTORY: usize = 0xf8;
const EXTRA: usize = 0x100;
/// Where a form has its number and its type.
const ID: usize = 0x14;
const TYPE: usize = 0x1a;

/// For answers that differ from round to round.
static SEED: AtomicU32 = AtomicU32::new(0);
/// Whether the model of what is shown is there, and whether the player sits.
pub static HAS_MODEL: AtomicBool = AtomicBool::new(false);
pub static IS_SEATED: AtomicBool = AtomicBool::new(true);
/// Whether one hears the work.
static IS_HEARD: AtomicBool = AtomicBool::new(false);
/// Whether the menu with the question is open.
pub static IS_ASKED: AtomicBool = AtomicBool::new(false);
/// What the game asks, as text.
pub static QUESTION: Mutex<Option<String>> = Mutex::new(None);
/// What the player looks for in the game.
static TAGS: Mutex<Option<Tags>> = Mutex::new(None);
/// The container that is linked to the workbench.
static LINKED: AtomicUsize = AtomicUsize::new(0);
/// The conditions of recipes, by the address of their list.
static CONDITIONS: Mutex<BTreeMap<Address, FormId>> = Mutex::new(BTreeMap::new());
/// The forms by where they are in the game.
static ADDRESSES: Mutex<BTreeMap<Address, FormId>> = Mutex::new(BTreeMap::new());
/// What [`super::player`] has for conditions.
static OTHER_CONDITIONS: AtomicUsize = AtomicUsize::new(0);
static FORMS: Mutex<Option<&'static Loaded>> = Mutex::new(None);

pub fn id_of(form: Address) -> FormId {
    FormId(if form == 0 { 0 } else { read(form, ID) })
}

/// Who a reference is.
fn who(reference: Address) -> u32 {
    if reference == 0 { 0 } else { read::<u32>(reference, 0x28) >> 11 }
}

fn number(about: &[u32], most: u32) -> u32 {
    about.iter().fold(mixed(&[SEED.load(Relaxed)]), |sum, number| mixed(&[sum, *number])) % most
}

/// Whether a condition of a recipe is true.
fn holds(function: u16, parameter: FormId) -> bool {
    number(&[function.into(), parameter.0], 8) != 0
}

/// The same for the port.
pub fn judge(condition: &Condition) -> bool {
    let parameter = condition.parameters[0].form;
    let is_form = form_of_number(parameter.0) != 0;
    holds(condition.function, if is_form { parameter } else { FormId(0) })
}

/// What a form says about itself.
pub fn description_of(id: FormId, forms: &Forms) -> Option<&str> {
    let armor = forms.armor.get(id).map(|form| &form.data.equipment.description);
    let weapon = || forms.weapons.get(id).map(|form| &form.data.equipment.description);
    let part = || forms.parts.get(id).map(|form| &form.data.description);
    let food = || forms.ingestibles.get(id).map(|form| &form.data.description);
    armor.or_else(weapon).or_else(part).or_else(food)?.as_deref()
}

/// Whether the player has a perk.
pub fn has_perk(perk: FormId) -> bool {
    number(&[perk.0, 77], 2) == 0
}

mod stand_ins {
    //! What the game calls instead of its own functions.

    use super::*;

    pub extern "win64" fn nothing() -> usize {
        0
    }

    /// `TESConditionItem::IsTrue`
    pub extern "win64" fn is_true(condition: Address, _: Address) -> bool {
        let parameter: Address = read(condition, 0x20);
        let is_form = locked(&FORMS).is_some_and(|loaded| loaded.addresses.values().any(|form| *form == parameter));
        holds(read(condition, 0x18), if is_form { id_of(parameter) } else { FormId(0) })
    }

    /// `TESCondition::IsTrue`. That of recipes is the port's, which `tests/crafting.rs` compares.
    pub extern "win64" fn are_true(conditions: Address, one: Address, other: Address) -> bool {
        let recipe = locked(&CONDITIONS).get(&conditions).copied();
        if let Some(recipe) = recipe {
            let forms = &locked(&FORMS).unwrap().forms;
            return forms.recipes.get(recipe).unwrap().data.conditions.hold(judge);
        }
        // SAFETY: the address of the stand-in that was there before, which has this signature.
        unsafe {
            let other_ones: extern "win64" fn(Address, Address, Address) -> bool =
                std::mem::transmute(OTHER_CONDITIONS.load(Relaxed));
            other_ones(conditions, one, other)
        }
    }

    /// `TESDescription::Get`. The game reads the texts from the plugins whenever it needs them.
    pub extern "win64" fn describe(description: Address, text: Address, _: Address) {
        let forms = &locked(&FORMS).unwrap().forms;
        // The description is a part of the form that begins right before it.
        let form = locked(&ADDRESSES).range(..description).next_back().map(|(_, form)| *form);
        let Some(words) = form.and_then(|form| description_of(form, forms)) else { return };
        // SAFETY: `BSString::Set`, with the signature of the original. It copies the text.
        unsafe {
            let set: unsafe extern "win64" fn(Address, *const c_char, u32) = std::mem::transmute(0x1_4004_4040_usize);
            set(text, c_text(words), 0);
        }
    }

    /// `Actor::GetPerkRank`
    pub extern "win64" fn perk_rank(_: Address, perk: Address) -> u64 {
        has_perk(id_of(perk)).into()
    }

    /// `TESObjectREFR::HasKeyword`, by the part of a reference that knows its labels.
    pub extern "win64" fn has_label(labels: Address, label: Address, _: Address) -> bool {
        label != 0 && (1..=read::<usize>(labels, 8)).any(|place| read::<Address>(labels, 8 + place * 8) == label)
    }

    /// `TESObjectREFR::GetLinkedRef`
    pub extern "win64" fn linked(from: Address, _: Address) -> Address {
        if who(from) == BENCH { LINKED.load(Relaxed) } else { 0 }
    }

    /// `TESObjectREFR::AddInventoryItem`
    pub extern "win64" fn add(to: Address, object: Address, extra: &Address, count: u32) {
        log(format!("{} x{count} to {}", id_of(object), who(to)));
        // SAFETY: `BGSInventoryList::AddItem` and `ExtraDataList::ExtraDataList`, with the signatures of the originals. As
        // there, each thing has extra data.
        unsafe {
            let add: unsafe extern "win64" fn(Address, Address, u32, Address, u16) =
                std::mem::transmute(0x1_401a_b460_usize);
            let new: unsafe extern "win64" fn(Address) -> Address = std::mem::transmute(0x1_4008_0750_usize);
            let extra = if *extra == 0 { new(zeros(0x28)) } else { *extra };
            add(read(to, INVENTORY), object, count, extra, 0);
        }
    }

    /// The function of references that takes something out of them.
    pub extern "win64" fn remove(from: Address, handle: &mut u32, removal: Address) -> Address {
        const OBJECT: usize = 0x20;
        const COUNT: usize = 0x28;
        let (object, count): (Address, u32) = (read(removal, OBJECT), read(removal, COUNT));
        // The original also takes nothing out of those who do not have it.
        if count > 0 {
            log(format!("{} x{count} from {}", id_of(object), who(from)));
        }
        let mut left = count;
        while left > 0 {
            // SAFETY: `BGSInventoryList::RemoveFromItem`, with the signature of the original. It gives how many were in the
            // first stack.
            let taken = unsafe {
                let remove: unsafe extern "win64" fn(Address, Address, u32, u32, bool) -> u32 =
                    std::mem::transmute(0x1_401a_bfb0_usize);
                remove(read(from, INVENTORY), object, 0, left, false)
            };
            assert!(taken > 0, "{} does not have that", who(from));
            left -= taken.min(left);
        }
        *handle = 0;
        std::ptr::from_mut(handle).expose_provenance()
    }

    /// `PlayerCharacter::RewardExperience`
    pub extern "win64" fn learn(_: Address, points: f32) {
        log(format!("learn {points}"));
    }

    /// `ItemCrafted::NotifyOfItemCrafted`
    pub extern "win64" fn crafted(_: Address, recipe: Address) {
        log(format!("made by {}", id_of(recipe)));
    }

    /// `BSTEventSource<TutorialEvent>::Notify`
    pub extern "win64" fn teach(_: Address, event: Address) {
        log(format!("teach {}", name_at(event)));
    }

    /// `SendHUDMessage::ShowHUDMessage`
    pub extern "win64" fn tell(text: *const c_char) {
        log(format!("tell {}", text_at(text)));
    }

    /// `MessageMenuManager::CreateOKMessage`
    pub extern "win64" fn refuse() {
        log("refuse");
    }

    /// `ExamineMenu::ShowConfirmMenu`
    pub extern "win64" fn ask(_: Address, question: Address, callback: Address) {
        const TEXT: usize = 0x8;
        const ACCEPT: usize = 0x10;
        const KIND: usize = 0x18;
        const NEEDS: usize = 0x20;
        const USED: usize = 0x28;
        let kind: u32 = read(question, KIND);
        let text = name_at(question + TEXT);
        // SAFETY: the signature of `BSFixedStringCS::QString`, which is at this address of the game.
        let accept = text_at(unsafe {
            std::mem::transmute::<usize, unsafe extern "win64" fn(Address) -> *const c_char>(0x1_41b4_2900)(
                question + ACCEPT,
            )
        });
        let about = match kind {
            0 => String::new(),
            1 => format!("{:?} {:?}", amounts_at(read(question, NEEDS)), amounts_at(question + USED)),
            2 => "gain".to_owned(),
            _ => "lack".to_owned(),
        };
        *locked(&QUESTION) = Some(format!("{kind} {text} {accept} {about}"));
        IS_ASKED.store(true, Relaxed);
        // SAFETY: `ExamineConfirmMenu::SetConfirmCallback`, with the signature of the original.
        unsafe {
            std::mem::transmute::<usize, unsafe extern "win64" fn(Address)>(0x1_40b1_4ee0)(callback);
        }
    }

    /// `UI::GetMenuOpen`
    pub extern "win64" fn is_open(_: Address, menu: Address) -> bool {
        match &*name_at(menu) {
            "ExamineConfirmMenu" => IS_ASKED.load(Relaxed),
            "PowerArmorModMenu" => IS_AT_POWER_ARMOR.load(Relaxed),
            _ => false,
        }
    }

    /// `ImageSpaceModifierInstanceForm::Trigger` and `Stop`
    pub extern "win64" fn show() -> usize {
        log("shown true");
        0
    }

    pub extern "win64" fn hide() {
        log("shown false");
    }

    /// `Inventory3DManager`
    pub extern "win64" fn new_stage(stage: Address) -> Address {
        /// The function for sticks is among these.
        static FUNCTIONS: [extern "win64" fn(); 0x10] = [turn; 0x10];
        write(stage, 0, FUNCTIONS.as_ptr());
        stage
    }

    extern "win64" fn turn() {
        log("turn");
    }

    pub extern "win64" fn pan(_: Address, by: &[f32; 2]) {
        log(format!("pan {}", Vec2::from(*by)));
    }

    pub extern "win64" fn open_stage() {
        log("stage true");
    }

    pub extern "win64" fn close_stage() {
        log("stage false");
    }

    pub extern "win64" fn load_model(_: Address, item: Address) {
        log(format!("model {}", id_of(read(item, 0))));
    }

    pub extern "win64" fn unload_model() {
        log("no model");
    }

    pub extern "win64" fn keep_place() {
        log("keep place");
    }

    pub extern "win64" fn hold() {
        log("hold true");
    }

    pub extern "win64" fn let_go() {
        log("hold false");
    }

    /// `ExamineMenu::GetCurrent3D` and `GetCurrent3DLoaded`
    pub extern "win64" fn model(_: Address) -> usize {
        usize::from(HAS_MODEL.load(Relaxed))
    }

    pub extern "win64" fn has_model(_: Address) -> bool {
        HAS_MODEL.load(Relaxed)
    }

    pub extern "win64" fn stop_glow() {
        log("no glow");
    }

    /// `WorkbenchMenuBase::PlayCraftingUseSound`
    pub extern "win64" fn play_used(_: Address, part: Address, is_last: bool) {
        log(format!("used {} {is_last}", id_of(part)));
    }

    /// `BSAudioManager::GetSoundHandle`. The only sounds that come here are those of the work.
    pub extern "win64" fn find_sound(_: Address, _: Address, sound: Address) -> bool {
        /// Where a form for a sound has what the game plays.
        const PLAYED: usize = 0x20;
        log(format!("work {}", id_of(sound - PLAYED)));
        true
    }

    pub extern "win64" fn is_heard(_: Address) -> bool {
        IS_HEARD.load(Relaxed)
    }

    pub extern "win64" fn play_sound(_: Address) -> bool {
        IS_HEARD.store(true, Relaxed);
        true
    }

    pub extern "win64" fn stop_sound(_: Address) -> bool {
        IS_HEARD.store(false, Relaxed);
        log("no work");
        true
    }

    /// The function of the player that says how they sit.
    pub extern "win64" fn posture(_: Address) -> u32 {
        const SITS: u32 = 3;
        if IS_SEATED.load(Relaxed) { SITS } else { 0 }
    }

    /// `TESFurniture::Activate`
    pub extern "win64" fn stand_up() -> bool {
        log("stand up");
        true
    }

    /// `FavoritesManager::IsComponentFavorite` and `ToggleComponentFavorite`
    pub extern "win64" fn is_tagged(_: Address, object: Address) -> bool {
        locked(&TAGS).as_ref().unwrap().has(id_of(object))
    }

    pub extern "win64" fn toggle_tag(_: Address, object: Address) {
        locked(&TAGS).as_mut().unwrap().toggle(id_of(object));
    }

    /// The function of the player that gives what they have on their body: nothing. Cards compare with that.
    pub extern "win64" fn body() -> Address {
        static NOTHING: [u128; 0x200] = [0; 0x200];
        static PLACE: AtomicUsize = AtomicUsize::new(0);
        PLACE.store((&raw const NOTHING).expose_provenance(), Relaxed);
        PLACE.as_ptr().expose_provenance()
    }

    /// What gives the object whose function it is.
    pub extern "win64" fn itself(node: Address) -> Address {
        node
    }

    /// An object whose functions all give itself, such as the gamepad.
    pub extern "win64" fn something() -> Address {
        static FUNCTIONS: [extern "win64" fn(Address) -> Address; 0x60] = [itself; 0x60];
        let object = zeros(0x1000);
        write(object, 0, FUNCTIONS.as_ptr());
        object
    }

    /// Something for the pane on which the menu shows things.
    pub extern "win64" fn give_node(_: Address, place: &mut Address) -> u32 {
        *place = something();
        0
    }

    /// Makes a handle that nobody looks for.
    pub extern "win64" fn no_handle(handle: &mut u32, _: Address) -> Address {
        *handle = 0;
        std::ptr::from_mut(handle).expose_provenance()
    }
}

/// The forms and numbers in an array of the game.
fn amounts_at(array: Address) -> Vec<(FormId, u32)> {
    const SIZE: usize = 0x10;
    let (items, count): (Address, u32) = (read(array, 0), read(array, 0x10));
    let item = |place: usize| (id_of(read(items, place * SIZE)), read(items, place * SIZE + 8));
    (0..count as usize).map(item).collect()
}

/// Puts a function into the place of one that has a stand-in already, whose address comes back.
fn redirect(game: &Game, address: usize, function: *const c_void) -> usize {
    // SAFETY: a jump of `Game::replace` is there, with the address of the function that it goes to after two bytes. The
    // code can be written, as for every function that is replaced.
    unsafe {
        let target = game.global::<usize>(address + 2);
        let before = target.read_unaligned();
        target.write_unaligned(function.expose_provenance());
        before
    }
}

/// Puts a function into the place of one of the game.
fn replace(address: usize, function: *const c_void) {
    /// `mov rax, …` and `jmp rax`.
    const JUMP: ([u8; 2], [u8; 2]) = ([0x48, 0xb8], [0xff, 0xe0]);
    // SAFETY: as `Game::replace`, which needs the game for itself: this runs while it is ours, and the signatures are
    // those of the originals, or nothing is read of them.
    unsafe {
        (address as *mut [u8; 2]).write(JUMP.0);
        ((address + 2) as *mut usize).write_unaligned(function.expose_provenance());
        ((address + 10) as *mut [u8; 2]).write(JUMP.1);
    }
}

/// Lets the game find what only menus of workbenches need.
fn prepare(game: &Game) {
    use stand_ins::*;
    let functions = [
        // `TESConditionItem::IsTrue` and `Actor::GetPerkRank`.
        (0x1_4072_c530, is_true as *const c_void),
        (0x1_40da_6600, perk_rank as _),
        (0x1_4048_1000, linked as _),
        (0x1_403f_bb00, add as _),
        (0x1_40db_90f0, learn as _),
        (0x1_40e9_6250, crafted as _),
        (0x1_40b1_4510, teach as _),
        (0x1_40ae_1e90, tell as _),
        (0x1_412a_da10, refuse as _),
        (0x1_40b2_15a0, ask as _),
        (0x1_4039_6840, show as _),
        (0x1_4039_6c50, hide as _),
        (0x1_4039_b690, nothing as _),
        // `Inventory3DManager`: its beginning and end, and what it does.
        (0x1_4128_9f80, new_stage as _),
        (0x1_4128_b2a0, pan as _),
        (0x1_4128_a280, nothing as _),
        (0x1_4128_a440, open_stage as _),
        (0x1_4128_a6a0, close_stage as _),
        (0x1_4128_c750, load_model as _),
        (0x1_4128_af80, unload_model as _),
        (0x1_4128_be30, keep_place as _),
        (0x1_4128_b630, nothing as _),
        (0x1_4128_b820, hold as _),
        (0x1_4128_b830, let_go as _),
        (0x1_40b1_f640, model as _),
        (0x1_40b1_f7c0, has_model as _),
        // `BSVisit::TraverseScenegraphGeometries`, which lets the model glow.
        (0x1_40b1_3a80, nothing as _),
        // `VatsEffectControl`
        (0x1_401e_8650, stop_glow as _),
        (0x1_401e_82a0, nothing as _),
        (0x1_401e_8220, nothing as _),
        (0x1_40be_afb0, play_used as _),
        // `BSAudioManager::QInstance`, and `BSSoundHandle`.
        (0x1_41ac_9a70, nothing as _),
        (0x1_41ac_a5d0, find_sound as _),
        (0x1_41ac_81f0, is_heard as _),
        (0x1_41ac_8040, play_sound as _),
        (0x1_41ac_8110, stop_sound as _),
        (0x1_4031_5610, stand_up as _),
        (0x1_4127_04b0, toggle_tag as _),
        // `ControlMap`, `BSInputEnableManager` and `MenuCursor`.
        (0x1_41b2_85a0, nothing as _),
        (0x1_41b2_8690, nothing as _),
        (0x1_41b2_0a70, nothing as _),
        (0x1_41b2_1ea0, nothing as _),
        (0x1_41b2_2460, nothing as _),
        (0x1_4211_3d10, nothing as _),
        (0x1_4211_3d40, nothing as _),
        (0x1_4211_3e30, nothing as _),
        // `AutoRumblePause`
        (0x1_41b2_5df0, nothing as _),
        (0x1_41b2_5e20, nothing as _),
        // `BSInputDeviceManager::QGamepad`.
        (0x1_41b2_bfd0, something as _),
        // `TaskQueueInterface::QueueInventoryItemStackUpdated`, which tells menus later.
        (0x1_40d6_0120, nothing as _),
        // `PlayerCharacter::UpdatePipboyRadNeedle`.
        (0x1_40eb_98b0, nothing as _),
        // `SendHUDMessage::ClearMessages`
        (0x1_40ae_26e0, nothing as _),
        // `BSModelDB::Demand`, `NiObject::Clone`, `Interface3D::Renderer` and `NiAVObject::Update`.
        (0x1_41c8_e0c0, give_node as _),
        (0x1_41b9_4b00, itself as _),
        (0x1_40ae_59b0, something as _),
        (0x1_40ae_5ca0, nothing as _),
        (0x1_40ae_5bc0, nothing as _),
        (0x1_40ae_5eb0, nothing as _),
        (0x1_40ae_5ec0, nothing as _),
        (0x1_40ae_5f70, nothing as _),
        (0x1_40ae_63d0, nothing as _),
        (0x1_40ae_6420, nothing as _),
        (0x1_40ae_6470, nothing as _),
        (0x1_41ba_3be0, nothing as _),
        // `IMenu::AdvanceMovie`: the test lets time go on itself.
        (0x1_4210_eed0, nothing as _),
        // Keeping messages about things together while several move.
        (0x1_40ec_2130, nothing as _),
        (0x1_40ec_2180, nothing as _),
        // `DeferredDeleter::Add`, `CreateHandle`, `Workshop::GetWorkshop`.
        (0x1_40d2_41c0, nothing as _),
        (0x1_4000_a8a0, no_handle as _),
        (0x1_401f_5800, nothing as _),
    ];
    for (address, function) in functions {
        replace(address, function);
    }
    redirect(game, 0x1_4127_0710, is_tagged as _);
    redirect(game, 0x1_4204_2160, is_open as _);
    redirect(game, 0x1_4014_faf0, describe as _);
    let before = redirect(game, 0x1_4072_af80, are_true as _);
    if before != are_true as *const () as usize {
        OTHER_CONDITIONS.store(before, Relaxed);
    }
}

/// Lets the game find a reference by a number.
fn give_handle(reference: Address, number: u32, game: &Game) {
    /// The game's list of all references with numbers, whose items are 16 bytes long.
    const HANDLES: usize = 0x1_438c_d030;
    const IS_USED: u32 = 1 << 26;
    const HAS_HANDLE: u32 = 1 << 10;
    /// Who counts references never gets to 0 here.
    const IN_USE: u32 = 0x100;
    write(reference, 0x28, number << 11 | HAS_HANDLE | IN_USE);
    let handle = HANDLES + number as usize * 16;
    // SAFETY: this is in the game's list, and nobody else has these numbers.
    unsafe {
        *game.global::<u32>(handle) = IS_USED;
        *game.global::<Address>(handle + 8) = reference + 0x20;
    }
}

/// A new list of extra data of the game.
fn extra_data(game: &Game) -> Address {
    call!(game, 0x1_4008_0750, fn(Address) -> Address, zeros(0x28))
}

/// The sounds of the work, as forms of the game with these numbers.
pub const KITCHEN_SOUND: FormId = FormId(0xfd00_0001);
pub const LABORATORY_SOUND: FormId = FormId(0xfd00_0002);
pub const SMITHY_SOUND: FormId = FormId(0xfd00_0003);

/// The default objects with the labels of both kinds of workbenches for recipes.
pub const KITCHEN_LABEL: &str = "WorkbenchCookingKeyword_DO";
pub const LABORATORY_LABEL: &str = "WorkbenchChemlabKeyword_DO";

/// The form that the game uses for something.
pub fn default_object(name: &str, forms: &Forms) -> FormId {
    let object = forms.named(Name::new(name)).and_then(|id| forms.default_objects.get(id));
    object.and_then(|object| object.data.form).unwrap_or_else(|| panic!("the owner's plugins have no {name}")).id
}

/// The game with everybody who takes part.
pub struct Room<'g> {
    pub game: &'g Game,
    pub loaded: &'static Loaded,
    player: Address,
    /// The workbench, and the form of it.
    bench: Address,
    furniture: Address,
    chest: Address,
}

/// What everybody has in a round.
pub struct Stocks {
    pub player: Both,
    pub bench: Both,
    /// Nothing if no container is linked to the workbench.
    pub chest: Option<Both>,
}

/// Does something in a room with a workbench.
pub fn with_room(action: impl FnOnce(&Room<'_>)) {
    /// Where the game has pointers to the one of their kind, whose functions have stand-ins.
    const ONLY_ONES: [usize; 9] = [
        0x1_458d_0898, // UI
        0x1_458d_0ac8, // UIMessageQueue
        0x1_458d_0ae8, // MessageMenuManager
        0x1_458d_0780, // BSInputEnableManager
        0x1_459d_a210, // ControlMap
        0x1_459d_a218, // PlayerControls
        0x1_45a6_7210, // MenuCursor
        0x1_45a5_fc90, // FavoritesManager
        0x1_4672_20e8, // ImageSpaceManager
    ];
    const SOUNDS: [(usize, FormId); 2] = [(0x1_458d_30f0, KITCHEN_SOUND), (0x1_458d_3128, LABORATORY_SOUND)];
    const LABELS_OF_KINDS: [(usize, &str); 2] = [(0x1_458e_3448, KITCHEN_LABEL), (0x1_458e_3480, LABORATORY_LABEL)];
    const LINK_TO_CONTAINER: usize = 0x1_458e_34b8;
    const INVENTORIES: usize = 0x1_458d_4980;
    const OPEN_FILE: usize = 0x1_42eb_9728;
    const PLAYER_NUMBER: usize = 0x1_45aa_4390;
    const PLAYER_REFERENCE: usize = 0x1_459d_6fd0;
    /// Where the player has what says how they sit.
    const POSTURE: usize = 0x128;
    const CONDITIONS_OF_RECIPE: usize = 0x58;
    with_player(|loaded, game, player| {
        *locked(&FORMS) = Some(loaded);
        let recipes = loaded.forms.recipes.iter();
        *locked(&CONDITIONS) = recipes.map(|form| (loaded.address(form.id) + CONDITIONS_OF_RECIPE, form.id)).collect();
        *locked(&ADDRESSES) = loaded.addresses.iter().map(|(id, address)| (*address, FormId(*id))).collect();
        prepare(game);

        let table = vec![stand_ins::nothing as *const () as usize; 0x200].leak();
        let player_table: Address = read(player, 0);
        for table in [table.as_mut_ptr().expose_provenance(), player_table] {
            write(table, 0x368, stand_ins::remove as *const () as usize);
        }
        write(player_table, 0x508, stand_ins::body as *const () as usize);
        write(player, 0x20, table.as_ptr());
        write(player, EXTRA, extra_data(game));
        let person = zeros(0x1000);
        write(person, TYPE, 0x2d_u8);
        write(player, BASE, person);
        write(player, POSTURE, vec![stand_ins::posture as *const () as usize; 0x40].leak().as_ptr());
        give_handle(player, PLAYER, game);
        let make = |number: u32, base: Address| {
            static LABELS: [extern "win64" fn(Address, Address, Address) -> bool; 4] = [stand_ins::has_label; 4];
            let reference = zeros(0x1000);
            write(reference, 0, table.as_ptr());
            write(reference, 0x20, table.as_ptr());
            write(reference, TYPE, 0x40_u8);
            write(reference, 0x50, LABELS.as_ptr());
            write(reference, EXTRA, extra_data(game));
            write(reference, BASE, base);
            give_handle(reference, number, game);
            reference
        };
        let furniture = zeros(0x1000);
        write(furniture, TYPE, 0x2a_u8);
        let bench = make(BENCH, furniture);
        let chest = make(CHEST, furniture);
        let inventories = call!(game, 0x1_40d4_5280, fn(Address) -> Address, zeros(0xd0));
        // SAFETY: the game has pointers and numbers there, and the stand-ins read nothing of what is there.
        unsafe {
            for address in ONLY_ONES {
                *game.global::<Address>(address) = zeros(0x1000);
            }
            /// Where the one for effects has them, and there the one for movement.
            const EFFECTS: usize = 0x18;
            const MOVEMENT: usize = 0x50;
            let [effects, movement] = [(); 2].map(|()| zeros(0x100));
            write(*game.global::<Address>(ONLY_ONES[8]), EFFECTS, effects);
            write(effects, MOVEMENT, movement);
            write(movement, 0, table.as_ptr());
            for (address, id) in SOUNDS {
                let sound = zeros(0x100);
                write(sound, ID, id.0);
                *game.global::<Address>(address) = sound;
            }
            for (address, name) in LABELS_OF_KINDS {
                *game.global::<Address>(address) = loaded.address(default_object(name, &loaded.forms));
            }
            *game.global::<Address>(LINK_TO_CONTAINER) =
                loaded.address(loaded.forms.keywords.iter().next().unwrap().id);
            *game.global::<Address>(INVENTORIES) = inventories;
            *game.global::<u32>(PLAYER_NUMBER) = PLAYER;
            *game.global::<Address>(PLAYER_REFERENCE) = player;
        }
        // SAFETY: the table of `BSScaleformFileOpener` has `OpenFileEx` there, which gives nothing for a file that is not
        // there. The movies ask for pictures of perks, which would need the archives.
        let opener = unsafe { game.global::<usize>(OPEN_FILE).replace(stand_ins::nothing as *const () as usize) };
        action(&Room { game, loaded, player, bench, furniture, chest });
        // SAFETY: as above.
        unsafe {
            *game.global::<usize>(OPEN_FILE) = opener;
            for address in ONLY_ONES.into_iter().chain([INVENTORIES, PLAYER_REFERENCE]) {
                *game.global::<Address>(address) = 0;
            }
        }
        *locked(&FORMS) = None;
    });
}

/// What can be at a workbench, and where else it can lie.
const MOST_OF_A_KIND: u32 = 30;

impl Room<'_> {
    /// Gives the workbench its kind and its labels, and everybody their things. The tags are what the player looks for.
    pub fn set_up(&self, seed: u32, kind: Kind, labels: &[FormId], stocks: &Stocks, tags: &Tags) {
        /// Where furniture has the kind of its workbench, and the flag of things that are not here.
        const WORKBENCH: usize = 0x178;
        let number: u8 = match kind {
            Kind::Other => 0,
            Kind::Weapons => 2,
            Kind::Cooking | Kind::Chemistry => 5,
            Kind::Armor => 7,
            Kind::PowerArmor => 8,
            Kind::Robots => 9,
        };
        SEED.store(seed, Relaxed);
        HAS_MODEL.store(false, Relaxed);
        IS_SEATED.store(true, Relaxed);
        IS_HEARD.store(false, Relaxed);
        IS_ASKED.store(false, Relaxed);
        *locked(&QUESTION) = None;
        *locked(&TAGS) = Some(tags.clone());
        write(self.furniture, WORKBENCH, number);
        write(self.bench, 0x58, labels.len());
        write(self.bench, 0x60, {
            let mut addresses = [0; 4];
            for (address, label) in addresses.iter_mut().zip(labels) {
                *address = self.loaded.address(*label);
            }
            addresses
        });
        LINKED.store(if stocks.chest.is_some() { self.chest } else { 0 }, Relaxed);
        let chest = stocks.chest.as_ref().map(|chest| (self.chest, chest, CHEST));
        for (reference, both, number) in
            [(self.player, &stocks.player, PLAYER), (self.bench, &stocks.bench, BENCH)].into_iter().chain(chest)
        {
            write(both.theirs, 0x74, number);
            write(reference, INVENTORY, both.theirs);
        }
        // In which order junk is used, which the game remembers.
        write(0x1_45a6_90d0, 0, false);
    }

    /// Things for recipes that take these, in most rounds enough for some of them, and other junk.
    pub fn stocks(&self, wanted: &[FormId], random: &mut Random) -> Stocks {
        let (game, loaded) = (self.game, self.loaded);
        let mut all = [(); 3].map(|()| Both::new(game));
        let junk: Vec<_> = loaded.forms.misc_items.iter().map(|form| form.id).collect();
        let sources = Sources::of(&loaded.forms);
        let (times, left_out) = pick(&[(0, 1), (1, 2), (4, 3), (4, 8)], random);
        for _ in 0..times {
            for need in wanted {
                if random.below(left_out) == 0 {
                    continue;
                }
                let object = sources.pick(*need, random);
                let object = if random.below(12) == 0 { pick(&junk, random) } else { object };
                if loaded.addresses.contains_key(&object.0) {
                    let count = 1 + random.below(MOST_OF_A_KIND);
                    let both = &mut all[random.below(3) as usize];
                    both.add(object, Stack::new(count, Particulars::default()), loaded, game);
                }
            }
        }
        let [player, bench, chest] = all;
        Stocks { player, bench, chest: (random.below(2) == 0).then_some(chest) }
    }

    /// The number by which a message says which workbench somebody uses.
    pub fn bench_number(&self) -> u32 {
        BENCH
    }

    /// The number of who has the things that are changed.
    pub fn source_number(&self) -> u32 {
        PLAYER
    }
}

/// What has each component.
struct Sources(BTreeMap<FormId, Vec<FormId>>);

impl Sources {
    fn of(forms: &Forms) -> Self {
        let mut sources: BTreeMap<FormId, Vec<FormId>> = BTreeMap::new();
        for item in &forms.misc_items {
            for (component, _) in &item.data.components {
                sources.entry(component.id).or_default().push(item.id);
            }
        }
        Self(sources)
    }

    /// Something that has it, or the thing itself.
    fn pick(&self, need: FormId, random: &mut Random) -> FormId {
        self.0.get(&need).map_or(need, |sources| pick(sources, random))
    }
}
