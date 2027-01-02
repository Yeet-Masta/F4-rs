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
use f4_forms::{FormId, Forms, condition::Condition, instance::Buildable};
use f4_gameplay::{
    crafting::{BenchForms, tags::Tags},
    inventory::{Particulars, Stack},
    workbench::places::ShownForms,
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
    player::{Both, IS_AT_POWER_ARMOR, mixed, some_particulars, with_player},
    read, text_at, write, zeros,
};

/// The numbers by which the game finds who takes part. Each is also the place among all handles.
pub const PLAYER: u32 = 1;
pub const BENCH: u32 = 2;
pub const CHEST: u32 = 3;
/// The first of other containers, and how many there are.
pub const OTHER: u32 = 4;
pub const OTHERS: u32 = 8;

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
/// The workshop of each reference that belongs to one.
pub static WORKSHOPS: Mutex<BTreeMap<u32, Workshop>> = Mutex::new(BTreeMap::new());

/// What there is of a settlement.
pub struct Workshop {
    /// Its workshop.
    pub reference: Address,
    /// Its container.
    pub container: Address,
    /// The containers of others that share with it.
    pub shared: Vec<Address>,
}
/// The conditions of recipes, by the address of their list.
static CONDITIONS: Mutex<BTreeMap<Address, FormId>> = Mutex::new(BTreeMap::new());
/// The forms by where they are in the game.
static ADDRESSES: Mutex<BTreeMap<Address, FormId>> = Mutex::new(BTreeMap::new());
/// What [`super::player`] has for conditions.
static OTHER_CONDITIONS: AtomicUsize = AtomicUsize::new(0);
static OTHER_PERKS: AtomicUsize = AtomicUsize::new(0);
static FORMS: Mutex<Option<&'static Loaded>> = Mutex::new(None);

pub fn id_of(form: Address) -> FormId {
    FormId(if form == 0 { 0 } else { read(form, ID) })
}

/// Who a reference is.
pub fn who(reference: Address) -> u32 {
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

    /// `TESObjectREFR::GetLinkedRef`, for the container of a workbench or of a workshop.
    pub extern "win64" fn linked(from: Address, _: Address) -> Address {
        let workshops = locked(&WORKSHOPS);
        let container =
            workshops.values().find(|workshop| workshop.reference == from).map(|workshop| workshop.container);
        container.unwrap_or_else(|| if who(from) == BENCH { LINKED.load(Relaxed) } else { 0 })
    }

    /// `Workshop::GetWorkshop`
    pub extern "win64" fn workshop_of(reference: Address) -> Address {
        locked(&WORKSHOPS).get(&who(reference)).map_or(0, |workshop| workshop.reference)
    }

    /// `TESObjectREFR::GetCurrentLocation`. Here, each workshop is a location of its own.
    pub extern "win64" fn location_of(reference: Address) -> Address {
        reference
    }

    /// `BGSLocation::FindLocationWithKeyword`
    pub extern "win64" fn itself_with_label(location: Address, _: Address) -> Address {
        location
    }

    /// `Workshop::AddOtherContainers`, which `tests/settlement_rules/sharing.rs` compares.
    pub extern "win64" fn add_others(containers: Address, location: Address, skips_player: bool) {
        assert!(!skips_player);
        let workshops = locked(&WORKSHOPS);
        let shared = workshops.values().find(|workshop| workshop.reference == location);
        // SAFETY: the game has the player there.
        let player = unsafe { (0x1_45aa_4388 as *const Address).read() };
        for container in shared.into_iter().flat_map(|workshop| workshop.shared.iter().copied()).chain([player]) {
            // SAFETY: adding a pointer to a `BSScrapArray`, with the signature of the original. It takes the pointer.
            unsafe {
                let add: unsafe extern "win64" fn(Address, &Address) = std::mem::transmute(0x1_4021_ecb0_usize);
                add(containers, &container);
            }
        }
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
        // What goes to somebody else is one thing of a stack, and keeps what makes it differ.
        let to: Address = read(removal, 0x30);
        let stack = if to == 0 { 0 } else { stack_of(removal) };
        if to != 0 {
            let item = item_of(read(from, INVENTORY), object);
            let extra: Address = read(nth_stack(item, stack), 0x18);
            log(format!("{} {:?} to {}", id_of(object), parts_of(extra), who(to)));
            // SAFETY: `BGSInventoryList::AddItem`, with the signature of the original. The extra data counts who has it.
            unsafe {
                write(extra, 0, read::<u32>(extra, 0) + 1);
                let add: unsafe extern "win64" fn(Address, Address, u32, Address, u16) =
                    std::mem::transmute(0x1_401a_b460_usize);
                add(read(to, INVENTORY), object, count, extra, 0);
            }
        }
        let mut left = count;
        while left > 0 {
            // SAFETY: `BGSInventoryList::RemoveFromItem`, with the signature of the original. It gives how many were in the
            // first stack.
            let taken = unsafe {
                let remove: unsafe extern "win64" fn(Address, Address, u32, u32, bool) -> u32 =
                    std::mem::transmute(0x1_401a_bfb0_usize);
                remove(read(from, INVENTORY), object, stack, left, false)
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

    /// `TaskQueueInterface::QueueSyncPowerArmorFurnitureVisuals`. It shows the frame, with a piece that is tried.
    pub extern "win64" fn show_frame(_: Address, _: Address, _: bool, piece: Address) {
        if piece == 0 || read::<Address>(piece, 0) == 0 {
            log("frame");
        } else {
            let first: Address = read(piece, 8);
            log(format!("frame with {} {:?}", id_of(read(piece, 0)), parts_of(read(first, 0x18))));
        }
    }

    /// `PowerArmor::HandleItemTransfer`
    pub extern "win64" fn hand_over(_: Address, piece: Address) {
        log(format!("moved {}", id_of(piece)));
    }

    /// `BGSPickupPutdownSounds`
    pub extern "win64" fn sound_up(object: Address, _: bool) -> Address {
        log(format!("sound of {} true", id_of(object)));
        0
    }

    pub extern "win64" fn sound_down(object: Address, _: bool) -> Address {
        log(format!("sound of {} false", id_of(object)));
        0
    }

    /// `TESObjectREFR_Events::SendOnPlayerModArmorWeapon`
    pub extern "win64" fn tell_scripts(object: Address, part: Address) {
        log(format!("modded {} with {}", id_of(object), id_of(part)));
    }

    /// `Workshop::SendItemScrappedEvent`
    pub extern "win64" fn scrapped() {
        log("scrapped");
    }

    /// `BGSEntryPoint::HandleEntryPoint`
    pub extern "win64" fn ask_perks(
        place: u32,
        owner: Address,
        one: Address,
        second: Address,
        third: Address,
        fourth: Address,
    ) {
        /// What is left of things that are taken apart. No perk changes that here.
        const SCRAP: u32 = 0x77;
        if place != SCRAP {
            // SAFETY: the address of the stand-in that was there before, which has this signature.
            unsafe {
                let ask: extern "win64" fn(u32, Address, Address, Address, Address, Address) =
                    std::mem::transmute(OTHER_PERKS.load(Relaxed));
                ask(place, owner, one, second, third, fourth);
            }
        }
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

    /// `PowerArmorModMenu::HighlightWeaponPart`, which also lets the menu tell its movie in the next frame.
    pub extern "win64" fn light_up(menu: Address) {
        const IS_NEW: usize = 0x558;
        write(menu, IS_NEW, true);
    }

    /// The model of power armor. All places for parts are in it.
    pub extern "win64" fn power_armor_model(_: Address) -> Address {
        if HAS_MODEL.load(Relaxed) { something() } else { 0 }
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

/// The parts that extra data of the game has, with their ranks.
fn parts_of(extra: Address) -> Vec<(FormId, u8)> {
    const PARTS: u8 = 0x35;
    let mut next: Address = if extra == 0 { 0 } else { read(extra, 8) };
    while next != 0 && read::<u8>(next, 0x12) != PARTS {
        next = read(next, 8);
    }
    let values: Address = if next == 0 { 0 } else { read(next, 0x18) };
    let count = if values == 0 { 0 } else { read::<u32>(read(values, 0), read::<u32>(values, 8) as usize) };
    let part = |place: usize| (FormId(read(read(values, 0), place * 8)), read(read(values, 0), place * 8 + 5));
    (0..(count & 0xff_ffff) as usize / 8).map(part).collect()
}

/// The forms and numbers in an array of the game.
fn amounts_at(array: Address) -> Vec<(FormId, u32)> {
    const SIZE: usize = 0x10;
    // What takes nothing has no array.
    if array == 0 {
        return Vec::new();
    }
    let (items, count): (Address, u32) = (read(array, 0), read(array, 0x10));
    let item = |place: usize| (id_of(read(items, place * SIZE)), read(items, place * SIZE + 8));
    (0..count as usize).map(item).collect()
}

/// The first stack that somebody wants to have removed, or 0.
fn stack_of(removal: Address) -> u32 {
    const INLINE: u32 = 1 << 31;
    const COUNT: usize = 0x18;
    if read::<u32>(removal, COUNT) == 0 {
        return 0;
    }
    let stacks = if read::<u32>(removal, 0) & INLINE != 0 { removal + 0x8 } else { read(removal, 0x8) };
    read(stacks, 0)
}

/// The `BGSInventoryItem` of a form in a list.
fn item_of(list: Address, object: Address) -> Address {
    const ITEMS: usize = 0x58;
    const SIZE: usize = 0x10;
    let (items, count): (Address, u32) = (read(list, ITEMS), read(list, ITEMS + 0x10));
    let mut all = (0..count as usize).map(|place| items + place * SIZE);
    all.find(|item| read::<Address>(*item, 0) == object).expect("whoever gives something has it")
}

/// A stack of an item by its place.
fn nth_stack(item: Address, place: u32) -> Address {
    (0..place).fold(read(item, 8), |stack, _| read(stack, 0x10))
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

/// Lets the game look at the stack that the player has chosen when it asks which places for parts there are.
///
/// The original always takes the parts of the first stack of its kind for that, whichever is chosen. So a piece for which
/// there are parts has no places if its first stack cannot have them. The port does not do that.
fn mend_places() {
    /// `UIUtils::ShouldShowModSlot`, and where it goes on after its first instructions.
    const SHOWS_PLACE: usize = 0x1_412c_1ce0;
    const BEGINNING: usize = 15;
    /// Room in a function that nobody calls, as it has a stand-in: `Workshop::AddOtherContainers`.
    const ROOM: usize = 0x1_401f_9090 + 0x40;
    /// `jmp [rip]`, before the address.
    const JUMP: [u8; 6] = [0xff, 0x25, 0, 0, 0, 0];

    extern "win64" fn shows_place(place: Address, item: Address, stack: Address, containers: Address) -> bool {
        let object: Address = if item == 0 { 0 } else { read(item, 0) };
        let item = [object, stack];
        // SAFETY: the beginning of the original is there, with its signature. It only reads the item.
        unsafe {
            let original: unsafe extern "win64" fn(Address, &[Address; 2], Address, Address) -> bool =
                std::mem::transmute(ROOM);
            original(place, &item, stack, containers)
        }
    }

    // SAFETY: as for `replace`. The instructions that move only store arguments, so they do the same everywhere.
    unsafe {
        if (SHOWS_PLACE as *const [u8; 2]).read() != [0x48, 0xb8] {
            let beginning = (SHOWS_PLACE as *const [u8; BEGINNING]).read();
            (ROOM as *mut [u8; BEGINNING]).write(beginning);
            ((ROOM + BEGINNING) as *mut [u8; 6]).write(JUMP);
            ((ROOM + BEGINNING + JUMP.len()) as *mut usize).write_unaligned(SHOWS_PLACE + BEGINNING);
        }
    }
    replace(SHOWS_PLACE, shows_place as _);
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
        (0x1_401f_5800, workshop_of as _),
        (0x1_4040_eff0, location_of as _),
        (0x1_4037_f0b0, itself_with_label as _),
        (0x1_401f_9090, add_others as _),
        (0x1_40d5_e930, show_frame as _),
        (0x1_409c_c290, hand_over as _),
        (0x1_4014_6f40, sound_up as _),
        (0x1_4014_7050, sound_down as _),
        // `UIUtils::PlayMenuSound` with a form.
        (0x1_412b_e3f0, nothing as _),
        (0x1_4043_87f0, tell_scripts as _),
        (0x1_401f_9060, scrapped as _),
        // `PowerArmorModMenu`: what it shows, whether that is there, and what glows.
        (0x1_40ba_34c0, power_armor_model as _),
        (0x1_40ba_35b0, light_up as _),
        (0x1_40ba_36c0, stop_glow as _),
    ];
    for (address, function) in functions {
        replace(address, function);
    }
    mend_places();
    redirect(game, 0x1_4127_0710, is_tagged as _);
    redirect(game, 0x1_4204_2160, is_open as _);
    redirect(game, 0x1_4014_faf0, describe as _);
    let before = redirect(game, 0x1_4072_af80, are_true as _);
    let perks = redirect(game, 0x1_4056_0d00, ask_perks as _);
    if perks != ask_perks as *const () as usize {
        OTHER_PERKS.store(perks, Relaxed);
    }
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
    pub bench: Address,
    furniture: Address,
    chest: Address,
    /// Containers that belong to nobody yet.
    pub others: Vec<Address>,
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
    const SOUNDS: [(usize, FormId); 3] =
        [(0x1_458d_30f0, KITCHEN_SOUND), (0x1_458d_3128, LABORATORY_SOUND), (0x1_458d_3160, SMITHY_SOUND)];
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
        // The original makes its container as one of the workshop's kind, which has to be something with room for things.
        let others = (OTHER..OTHER + OTHERS).map(|number| make(number, person)).collect();
        let defaults = call!(game, 0x1_4006_b2a0, fn() -> Address);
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
            let forms = BenchForms::find(&loaded.forms);
            let shown = ShownForms::find(&loaded.forms);
            let objects = [
                (0x1_458e_3018, forms.skill_labels.map(|list| list.id)),
                (0x1_458e_3050, forms.skill_ranks.map(|list| list.id)),
                (0x1_459d_de80, shown.places.map(|list| list.id)),
                (0x1_459d_c868, forms.scrap_recipe.map(|label| label.id)),
                (0x1_459d_c7f8, forms.not_scrap.map(|label| label.id)),
            ];
            for (address, form) in objects {
                let form = form.unwrap_or_else(|| panic!("no form for {address:#x}"));
                *game.global::<Address>(address) = loaded.address(form);
            }
            /// Where the list of default objects has the label of parts that stand for none.
            const NO_PART: usize = 0xb18;
            write(defaults, NO_PART, loaded.address(forms.no_part.expect("the label for no part").id));
            *game.global::<Address>(LINK_TO_CONTAINER) =
                loaded.address(loaded.forms.keywords.iter().next().unwrap().id);
            *game.global::<Address>(INVENTORIES) = inventories;
            *game.global::<u32>(PLAYER_NUMBER) = PLAYER;
            *game.global::<Address>(PLAYER_REFERENCE) = player;
        }
        // SAFETY: the table of `BSScaleformFileOpener` has `OpenFileEx` there, which gives nothing for a file that is not
        // there. The movies ask for pictures of perks, which would need the archives.
        let opener = unsafe { game.global::<usize>(OPEN_FILE).replace(stand_ins::nothing as *const () as usize) };
        action(&Room { game, loaded, player, bench, furniture, chest, others });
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
    /// What the game's menu has in its lists, for who looks for a mistake.
    pub fn describe(&self, menu: Address) -> String {
        const INLINE: u32 = 1 << 31;
        let (entries, count): (Address, u32) = (read(menu, 0x3d0), read(menu, 0x3e0));
        let entry = |place: usize| {
            let entry = entries + place * 0x20;
            let stacks = if read::<u32>(entry, 8) & INLINE != 0 { entry + 0x10 } else { read(entry, 0x10) };
            (0..read::<u32>(entry, 0x18) as usize).map(|place| read::<u16>(stacks, place * 2)).collect::<Vec<_>>()
        };
        let entries: Vec<_> = (0..count as usize).map(entry).collect();
        let list: Address = read(self.player, INVENTORY);
        let (items, held): (Address, u32) = (read(list, 0x58), read(list, 0x68));
        let item = |place: usize| {
            let item = items + place * 0x10;
            let mut stack: Address = read(item, 8);
            let mut text = format!("{}:", id_of(read(item, 0)));
            while stack != 0 {
                let (marks, count): (u16, u32) = (read(stack, 0x24), read(stack, 0x20));
                text += &format!(" {marks:#x} x{count} {:?}", parts_of(read(stack, 0x18)));
                stack = read(stack, 0x10);
            }
            text
        };
        let items: Vec<_> = (0..held as usize).map(item).collect();
        let stack: Address = read(menu, 0x550 - 8 + 8);
        let modded =
            (id_of(read(menu, 0x548)), stack != 0, if stack == 0 { vec![] } else { parts_of(read(stack, 0x18)) });
        let items = (modded, items);
        let (slots, slot): (u32, u32) = (read(menu, 0x450), read(menu, 0x460));
        let choices: u32 = read(menu, 0x2e0);
        format!("{entries:?} {items:#?} {slots} places, {slot}, {choices} choices")
    }

    /// Pieces of power armor for the player and for the frame, which is the workbench then, and loose parts for them.
    pub fn pieces(&self, stocks: &mut Stocks, random: &mut Random) {
        let (game, loaded) = (self.game, self.loaded);
        let forms = &loaded.forms;
        let label = ShownForms::find(forms).power_armor.expect("the label of power armor");
        let all: Vec<_> = forms.armor.iter().filter(|form| form.data.equipment.keywords.0.contains(&label)).collect();
        let some = |random: &mut Random| {
            let piece = pick(&all, random);
            let particulars = Particulars { unique: None, ..some_particulars(piece.id, random, forms) };
            (piece, Stack::new(1, particulars))
        };
        for _ in 0..1 + random.below(5) {
            let (piece, stack) = some(random);
            stocks.player.add(piece.id, stack, loaded, game);
        }
        // Each part of the body has one piece at most.
        let mut covered = 0;
        for _ in 0..random.below(6) {
            let (piece, stack) = some(random);
            if covered & piece.data.body_parts == 0 {
                covered |= piece.data.body_parts;
                stocks.bench.add(piece.id, stack, loaded, game);
            }
        }
        let own = [&stocks.player, &stocks.bench].map(|both| both.ours.held().iter().map(|held| held.object()));
        let own: Vec<_> = own.into_iter().flatten().collect();
        for object in own {
            let Some(buildable) = Buildable::find(forms, object) else { continue };
            for part in forms.parts.iter().filter(|part| part.data.target == Some(buildable.tag)) {
                let item = part.data.loose_item.filter(|item| forms.misc_items.get(item.id).is_some());
                let Some(item) = item.filter(|_| random.below(40) == 0) else { continue };
                let rank = 1 + random.below(3);
                let particulars = Particulars { part_rank: Some(rank), ..Particulars::default() };
                let to = if random.below(2) == 0 { &mut stocks.player } else { &mut stocks.bench };
                if to.ours.get(item.id).is_none() {
                    to.add(item.id, Stack::new(1, particulars), loaded, game);
                    // `ExtraDataList::SetModRank`
                    let extra: Address = read(nth_stack(item_of(to.theirs, loaded.address(item.id)), 0), 0x18);
                    call!(game, 0x1_4008_9630, fn(Address, u32), extra, rank);
                }
            }
        }
    }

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
        IS_AT_POWER_ARMOR.store(kind == Kind::PowerArmor, Relaxed);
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
        let [player, bench, chest] = [(); 3].map(|()| Both::new(self.game));
        let mut stocks = Stocks { player, bench, chest: (random.below(2) == 0).then_some(chest) };
        self.fill(&mut stocks, wanted, random);
        stocks
    }

    /// Puts such things into what somebody has already.
    pub fn fill(&self, stocks: &mut Stocks, wanted: &[FormId], random: &mut Random) {
        let (game, loaded) = (self.game, self.loaded);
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
                    let both = match (random.below(3), &mut stocks.chest) {
                        (0, Some(chest)) => chest,
                        (0 | 1, _) => &mut stocks.bench,
                        _ => &mut stocks.player,
                    };
                    both.add(object, Stack::new(count, Particulars::default()), loaded, game);
                }
            }
        }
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
