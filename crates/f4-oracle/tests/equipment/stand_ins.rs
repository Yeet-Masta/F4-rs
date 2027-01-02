//! What the game calls instead of its own functions: models, sounds, menus and scripts write down what they are asked,
//! and what depends on the rest of somebody is answered by numbers that the port gets too.

use std::{
    collections::BTreeMap,
    ffi::{CStr, c_char, c_void},
    sync::Mutex,
};

use f4_forms::{FormId, FormType, Link, actor_value::ActorValue, equipment::Weapon};
use f4_gameplay::equipment::{Deed, Message, Noise, Place};
use f4_oracle::game::Game;

use super::{Address, locked, read, write, zeros};

/// What both are told about somebody.
#[derive(Clone, Copy, Debug, Default)]
pub struct Truth {
    /// Decides what is crippled, which magic works, and the like.
    pub seed: u32,
    pub is_dead: bool,
    pub is_in_power_armor: bool,
    pub fights_from_furniture: bool,
    pub shines: bool,
    pub is_fighting: bool,
    /// Whether the place where they are belongs to somebody.
    pub is_on_property: bool,
}

pub static TRUTH: Mutex<Truth> = Mutex::new(Truth {
    seed: 0,
    is_dead: false,
    is_in_power_armor: false,
    fights_from_furniture: false,
    shines: false,
    is_fighting: false,
    is_on_property: false,
});

static DEEDS: Mutex<Vec<Deed>> = Mutex::new(Vec::new());

pub fn take_deeds() -> Vec<Deed> {
    std::mem::take(&mut *locked(&DEEDS))
}

fn did(deed: Deed) {
    locked(&DEEDS).push(deed);
}

pub fn id_of(form: Address) -> FormId {
    FormId(if form == 0 { 0 } else { read(form, 0x14) })
}

/// Whether something is so for somebody, in one of `one_in` cases.
fn is_so(seed: u32, number: u32, one_in: u32) -> bool {
    let mixed = (number ^ seed).wrapping_mul(0x9e37_79b1);
    (mixed >> 16).is_multiple_of(one_in)
}

pub fn is_crippled(value: FormId, seed: u32) -> bool {
    is_so(seed, value.0, 9)
}

pub fn can_wear_magic(magic: FormId, seed: u32) -> bool {
    !is_so(seed, magic.0, 7)
}

pub fn is_attacking(place: u32, seed: u32) -> bool {
    is_so(seed, place.wrapping_add(77), 5)
}

pub fn is_starting(place: u32, seed: u32) -> bool {
    is_so(seed, place.wrapping_add(5), 3)
}

/// How many shots are left in the weapon at a place.
pub fn rounds_at(place: u32, seed: u32) -> u32 {
    (seed.wrapping_mul(0x9e37_79b1) >> 16).wrapping_add(place) % 9
}

/// Whether a race has animations for a weapon, and whether it has any for weapons. Here, that is the same for all weapons.
fn animations(seed: u32) -> [bool; 2] {
    [!is_so(seed, 0x55, 3), !is_so(seed, 0x66, 2)]
}

pub fn has_animations(seed: u32) -> bool {
    let [for_this, for_any] = animations(seed);
    for_this || !for_any
}

pub fn damage_per_second(weapon: FormId, has_parts: bool) -> f32 {
    (weapon.0.wrapping_mul(0x9e37_79b1) >> 20) as f32 * 0.25 + f32::from(has_parts)
}

/// `BGSAnimationSubGraphDataSingleton::HasSubgraphData`, for labels and for anything.
extern "win64" fn has_these_animations() -> bool {
    animations(locked(&TRUTH).seed)[0]
}

extern "win64" fn has_any_animations() -> bool {
    animations(locked(&TRUTH).seed)[1]
}

/// `CombatFormulas::CalcCombatWeaponDPS`.
extern "win64" fn judge(_who: Address, _: Address, weapon: &[Address; 2]) -> f32 {
    damage_per_second(id_of(weapon[0]), weapon[1] != 0)
}

/// Whether somebody took something from them.
pub fn is_changed(seed: u32) -> bool {
    is_so(seed, 0x77, 2)
}

extern "win64" fn was_changed() -> bool {
    is_changed(locked(&TRUTH).seed)
}

extern "win64" fn power_armor_again(_who: Address) {
    did(Deed::PowerArmorAgain);
}

/// What perks make of a number for armor.
pub fn ask_perks_of(armor: FormId, place: u32, number: f32) -> f32 {
    number * (1.0 + (armor.0 % 5) as f32 * 0.1) + place as f32 * 0.125
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn no_cost() -> f32 {
    0.0
}

extern "win64" fn ask_perks(place: u32, _who: Address, thing: &[Address; 2], number: &mut f32) {
    *number = ask_perks_of(id_of(thing[0]), place, *number);
}

extern "win64" fn tell_scripts(_who: Address, object: u32, unique: u16, reference: u32, is_on: bool) {
    did(Deed::ScriptsTold {
        object: FormId(object),
        unique: (unique != 0).then_some(unique),
        reference: (reference != 0).then_some(FormId(reference)),
        is_on,
    });
}

extern "win64" fn tell_put_on(object: Address, _who: Address) {
    did(Deed::PutOn(id_of(object)));
}

/// `BSTEventSource<ActorEquipManagerEvent::Event>::Notify`.
extern "win64" fn tell_asked(_source: Address, event: Address) {
    const IS_OFF: u16 = 1;
    did(Deed::Asked { object: id_of(read(read(event, 8), 0)), is_on: read::<u16>(event, 0) != IS_OFF });
}

extern "win64" fn tell_weapon_changed(_process: Address, event: &[u32; 2]) {
    did(Deed::WeaponChanged(Place(event[1])));
}

/// Where somebody near has what they use, and how large each of these is.
pub const MIDDLE_HIGH: usize = 8;
pub const IN_USE: usize = 0x288;
pub const ITEM_SIZE: usize = 0x28;
/// Where data of a weapon has its ammunition.
pub const AMMO: usize = 0x10;

extern "win64" fn load(process: Address, place: u32, ammo: Address) {
    let near: Address = read(process, MIDDLE_HIGH);
    if near == 0 {
        return;
    }
    let (items, count): (Address, u32) = (read(near, IN_USE), read(near, IN_USE + 0x10));
    let item = (0..count as usize).map(|item| items + item * ITEM_SIZE).find(|item| read::<u32>(*item, 0x18) == place);
    let data = item.map_or(0, |item| read::<Address>(item, 0x20));
    if data != 0 && read::<Address>(data, AMMO) != ammo {
        write(data, AMMO, ammo);
        did(Deed::AmmoChanged(Place(place), (ammo != 0).then(|| id_of(ammo))));
    }
}

/// `EquippedWeaponData::EquippedWeaponData`, which makes sounds and models ready.
extern "win64" fn make_weapon_data(new: Address) -> Address {
    static TABLE: Mutex<usize> = Mutex::new(0);
    let mut table = locked(&TABLE);
    if *table == 0 {
        /// The table of functions of the original, of which the last one says the class.
        const ORIGINAL: usize = 0x1_42d4_2758;
        let functions = zeros(0x40);
        for place in 0..8 {
            write(functions, place * 8, nothing as *const () as usize);
        }
        write(functions, 0x20, read::<usize>(ORIGINAL, 0x20));
        *table = functions;
    }
    for place in 0..0xa8 / 8 {
        write(new, place * 8, 0_usize);
    }
    write(new, 0, *table);
    new
}

extern "win64" fn change_animations(_who: Address, _can_hide: bool) {
    did(Deed::AnimationsChanged);
}

extern "win64" fn change_damage(_who: Address, _target: Address) {
    did(Deed::DamageChanged);
}

extern "win64" fn stop_attack(_who: Address) {
    did(Deed::AttackStopped);
}

extern "win64" fn attacks(_who: Address, place: u32) -> bool {
    is_attacking(place, locked(&TRUTH).seed)
}

extern "win64" fn crippled(_who: Address, value: Address) -> bool {
    is_crippled(id_of(value), locked(&TRUTH).seed)
}

extern "win64" fn fights_from_furniture(_who: Address) -> bool {
    locked(&TRUTH).fights_from_furniture
}

extern "win64" fn is_in_power_armor(_who: Address) -> bool {
    locked(&TRUTH).is_in_power_armor
}

extern "win64" fn is_dead(_who: Address, _counts_dying: bool) -> bool {
    locked(&TRUTH).is_dead
}

extern "win64" fn shines(_who: Address) -> bool {
    locked(&TRUTH).shines
}

extern "win64" fn change_gun() -> bool {
    did(Deed::GunChanging);
    true
}

extern "win64" fn light_off(_who: Address) {
    did(Deed::LightOff);
}

pub extern "win64" fn change_resistances(_who: Address) {
    did(Deed::ResistancesChanged);
}

extern "win64" fn list_anew(_who: &u32, object: Address) {
    did(Deed::Listed(id_of(object)));
}

/// `SendHUDMessage::ShowHUDMessage`.
extern "win64" fn say(text: *const c_char) {
    // SAFETY: the game passes text that ends with a zero.
    let text = unsafe { CStr::from_ptr(text) }.to_str().unwrap();
    did(Deed::Said(match text {
        "You cannot equip this item." => Message::CannotPutOn,
        "You cannot unequip this item." => Message::CannotTakeOff,
        "You cannot equip this item right now." => Message::CannotUseMagic,
        "Cannot equip weapon, your arm is damaged." => Message::ArmIsCrippled,
        "You must repair this item before equipping it." => Message::IsBroken,
        "Mods can only be attached at a workbench." => Message::CannotPutOnPart,
        "You cannot equip this while in Power Armor." => Message::IsInPowerArmor,
        "You must be in Power Armor to equip this." => Message::NeedsPowerArmor,
        "You shouldn't eat that." => Message::IsNoFood,
        "You can not eat quest items." => Message::QuestNeedsFood,
        "You have been disarmed!" => Message::LostWeapon,
        named if named.ends_with("was equipped.") => return did(Deed::SaidPutOn(FormId(0))),
        other => panic!("the game says {other:?}"),
    }));
}

extern "win64" fn end_magic(_who: Address, object: Address, _is_held: bool) {
    did(Deed::MagicEnds(id_of(object)));
}

extern "win64" fn begin_magic(_who: Address, thing: &[Address; 2], _extra: Address) {
    did(Deed::MagicBegins(id_of(thing[0]), Box::default()));
}

extern "win64" fn magic_works(_who: Address, magic: Address) -> bool {
    can_wear_magic(id_of(magic), locked(&TRUTH).seed)
}

extern "win64" fn weapon_ready(_who: Address, thing: &[Address; 2], place: u32) {
    did(Deed::WeaponReady(id_of(thing[0]), Place(place)));
}

extern "win64" fn weapon_done(_who: Address, weapon: Address) -> bool {
    did(Deed::WeaponDone(id_of(weapon), Place::NONE));
    false
}

extern "win64" fn count_ammo(_who: Address, _thing: &[Address; 2], _place: u32) {
    did(Deed::AmmoCounted(Place::NONE));
}

extern "win64" fn count_stand_ins(_who: Address) {
    did(Deed::AmmoCounted(Place::NONE));
}

extern "win64" fn hear(_who: Address, object: Address, is_picked_up: bool, is_used: bool) {
    let noise = match (is_picked_up, is_used) {
        (_, true) => Noise::Use,
        (true, false) => Noise::PickUp,
        (false, false) => Noise::PutDown,
    };
    did(Deed::Heard(id_of(object), noise));
}

extern "win64" fn hear_lamp(_who: Address, _name: Address) {
    did(Deed::Heard(FormId(0), Noise::Lamp));
}

extern "win64" fn show_weapon(_tasks: Address, _who: Address, thing: &[Address; 2], place: u32) {
    did(Deed::Shown(id_of(thing[0]), Place(place)));
}

extern "win64" fn show(_tasks: Address, _who: Address, thing: Address, place: u32) {
    did(Deed::Shown(id_of(thing), Place(place)));
}

extern "win64" fn hide_weapon(_tasks: Address, _who: Address, weapon: Address, place: u32) {
    did(Deed::Hidden(id_of(weapon), Place(place)));
}

/// `Actor::RemoveTorch` and `TESObjectREFR::RemoveAmmo`, which are not told what it is.
extern "win64" fn hide(_who: Address, place: u32) {
    did(Deed::Hidden(FormId(0), Place(place)));
}

extern "win64" fn change_body(_process: Address, flag: u32) {
    /// The flag for the whole model. The others come with it.
    const MODEL: u32 = 1;
    if flag == MODEL {
        did(Deed::BodyChanged);
    }
}

/// How many parts a body has, how large each is, and where the thing on it and its model are.
pub const PARTS: usize = 0x2c;
pub const PART_SIZE: usize = 0x58;
pub const THING: usize = 0x10;
pub const MODEL: usize = 0x30;

extern "win64" fn hide_armor(body: Address, model: Address) {
    let parts = (0..PARTS).map(|part| body + part * PART_SIZE);
    for part in parts.filter(|part| read::<Address>(*part, MODEL) == model) {
        write(part, MODEL, 0_usize);
        write(part, THING, 0_usize);
    }
    // The tests give each thing the address of its form as its model.
    did(Deed::ArmorHidden(id_of(model)));
}

extern "win64" fn skin(person: Address) -> Address {
    read(person, 0x200)
}

extern "win64" fn add_power_armor(_who: Address, armor: Address) {
    did(Deed::PowerArmorChanged { object: id_of(armor), condition: Some(1.0) });
}

/// The pieces of power armor. The original only looks for the label in the function that is replaced.
pub static PIECES: Mutex<Vec<FormId>> = Mutex::new(Vec::new());

extern "win64" fn remove_power_armor(_who: Address, armor: Address) {
    if !locked(&PIECES).contains(&id_of(armor)) {
        return;
    }
    did(Deed::PowerArmorChanged { object: id_of(armor), condition: None });
}

extern "win64" fn change_weight(_who: Address) {
    did(Deed::WeightChanged);
}

/// `ActorValueOwner::ModActorValue`, as armor and weapons use it.
pub extern "win64" fn change_value(_who: Address, _kind: u32, value: Address, by: f32) {
    did(Deed::ValueChanged(Link::<ActorValue>::new(id_of(value)), by));
}

/// The bases of actor values that were set.
pub static BASES: Mutex<BTreeMap<FormId, f32>> = Mutex::new(BTreeMap::new());

/// `ActorValueOwner::SetBaseActorValue` and `SetActorValue`, and `ModBaseActorValue`.
pub extern "win64" fn set_base(_who: Address, value: Address, number: f32) {
    locked(&BASES).insert(id_of(value), number);
}

pub extern "win64" fn add_to_base(_who: Address, value: Address, by: f32) {
    *locked(&BASES).entry(id_of(value)).or_default() += by;
}

extern "win64" fn poison(_who: Address, poison: Address) {
    did(Deed::PoisonChosen(id_of(poison)));
}

/// Food and drinks that were used.
pub static EATEN: Mutex<Vec<(FormId, u32)>> = Mutex::new(Vec::new());

pub fn goes_down(object: FormId) -> bool {
    !object.0.is_multiple_of(5)
}

extern "win64" fn eat(_who: Address, object: Address, stack: u32) -> bool {
    locked(&EATEN).push((id_of(object), stack));
    goes_down(id_of(object))
}

/// `TESObjectREFR::AddInventoryItem`.
extern "win64" fn add(to: Address, object: Address, extra: &Address, count: u32) {
    type NewExtra = unsafe extern "win64" fn(Address) -> Address;
    type Add = unsafe extern "win64" fn(Address, Address, u32, Address, u16);
    // SAFETY: this is called by the game, so it is there: `ExtraDataList::ExtraDataList`, `BGSInventoryList::AddItem`.
    let (new_extra, add) = unsafe {
        (std::mem::transmute::<usize, NewExtra>(0x1_4008_0750), std::mem::transmute::<usize, Add>(0x1_401a_b460))
    };
    // SAFETY: as above. Everybody here has a list, and as in the original, each thing has extra data.
    unsafe {
        let extra = if *extra == 0 { new_extra(zeros(0x28)) } else { *extra };
        add(read(to, super::person::INVENTORY), object, count, extra, 0);
    }
}

/// `Actor::RemoveItem`, which only takes all of some ammunition here that stands for another one.
extern "win64" fn remove(from: Address, handle: &mut u32, removal: Address) -> Address {
    type Remove = unsafe extern "win64" fn(Address, Address, u32, u32, bool) -> u32;
    let (object, mut left): (Address, u32) = (read(removal, 0x20), read(removal, 0x28));
    // SAFETY: this is called by the game, so it is there: `BGSInventoryList::RemoveItem`.
    let take = unsafe { std::mem::transmute::<usize, Remove>(0x1_401a_bfb0) };
    if left > 0 {
        did(Deed::Listed(id_of(object)));
    }
    while left > 0 {
        // SAFETY: as above. The first stack is there as long as there is something.
        let taken = unsafe { take(read(from, super::person::INVENTORY), object, FIRST_STACK, left, false) };
        if taken == 0 {
            break;
        }
        left -= taken.min(left);
    }
    *handle = 0;
    std::ptr::from_mut(handle).expose_provenance()
}
const FIRST_STACK: u32 = 0;

/// What lies in the world: a reference that the game finds by its number.
pub static LYING: Mutex<Address> = Mutex::new(0);

/// What was put into the world, how many, and its extra data.
pub static DROPPED: Mutex<Vec<(FormId, u32, Address)>> = Mutex::new(Vec::new());

/// `TESObjectREFR::DropItemIntoWorld`.
extern "win64" fn put_into_world(
    _who: Address,
    handle: &mut u32,
    object: Address,
    count: u32,
    _before: Address,
    _place: Address,
    _angle: Address,
    extra: Address,
) -> Address {
    locked(&DROPPED).push((id_of(object), count, extra));
    write(extra, 0, read::<u32>(extra, 0) + 1);
    let lying = *locked(&LYING);
    write(lying, 0x100, extra);
    write(lying, 0xe0, object);
    *handle = super::person::LYING_HANDLE;
    std::ptr::from_mut(handle).expose_provenance()
}

extern "win64" fn starts(_who: Address, place: u32) -> bool {
    is_starting(place, locked(&TRUTH).seed)
}

extern "win64" fn fights(_who: Address) -> bool {
    locked(&TRUTH).is_fighting
}

/// `TESObjectCELL::GetOwner`, of which only whether there is one is asked.
extern "win64" fn owner_of_place(place: Address) -> Address {
    if locked(&TRUTH).is_on_property { place } else { 0 }
}

/// `AIProcess::GetOccupiedFurniture`, whose furniture is what lies in the world here.
extern "win64" fn furniture(_process: Address, handle: &mut u32) -> Address {
    *handle = super::person::LYING_HANDLE;
    std::ptr::from_mut(handle).expose_provenance()
}

extern "win64" fn disarmed() {
    did(Deed::Disarmed);
}

extern "win64" fn so() -> bool {
    true
}

/// `TESForm::IsReference`.
extern "win64" fn itself(who: Address) -> Address {
    who
}

/// `Actor::GetRace`.
extern "win64" fn race(who: Address) -> Address {
    read(who, super::person::RACE)
}

/// The extra data of a kind in a list of the game.
pub fn extra_of(list: Address, kind: u8) -> Option<Address> {
    let mut next: Address = if list == 0 { 0 } else { read(list, 8) };
    while next != 0 {
        if read::<u8>(next, 0x12) == kind {
            return Some(next);
        }
        next = read(next, 8);
    }
    None
}

/// Whether the models of something are there that waits for them.
pub fn is_ready(object: FormId, seed: u32) -> bool {
    !is_so(seed, object.0 ^ 0x1234, 3)
}

/// `QueuedItem::QueueFiles`.
extern "win64" fn read_models(waiting: Address) {
    const FILES: usize = 0x30;
    const REFERENCES: usize = 0x30;
    let files = zeros(0x40);
    write(files, 0, id_of(read(waiting, 8)).0);
    write(files, REFERENCES, 0x1000_u32);
    write(waiting, FILES, files);
}

extern "win64" fn are_read(files: Address) -> bool {
    is_ready(FormId(read(files, 0)), locked(&TRUTH).seed)
}

extern "win64" fn use_with_animation() -> bool {
    false
}

/// The same deed without what the game is not told or does not tell at this point.
pub fn comparable(deed: Deed, type_of: impl Fn(FormId) -> Option<f4_formats::plugin::Tag>) -> Deed {
    match deed {
        Deed::MagicBegins(object, _) => Deed::MagicBegins(object, Box::default()),
        Deed::WeaponDone(object, _) => Deed::WeaponDone(object, Place::NONE),
        Deed::AmmoCounted(_) => Deed::AmmoCounted(Place::NONE),
        Deed::PowerArmorChanged { object, condition } => {
            Deed::PowerArmorChanged { object, condition: condition.map(|_| 1.0) }
        }
        Deed::SaidPutOn(_) => Deed::SaidPutOn(FormId(0)),
        Deed::Heard(_, Noise::Lamp) => Deed::Heard(FormId(0), Noise::Lamp),
        Deed::Hidden(object, place) if type_of(object) != Some(Weapon::TAG) => Deed::Hidden(FormId(0), place),
        other => other,
    }
}

/// Lets the game call all of these.
pub fn replace(game: &mut Game) {
    let functions: [(usize, *const c_void); 117] = [
        // `TESForm::GetFormByNumericID` and the like are in `loaded`. `BGSEntryPoint::HandleEntryPoint`.
        (0x1_4056_0d00, ask_perks as _),
        // `TESObjectREFR_Events::SendEquip`, `ActorItemEquipped::NotifyOfEquip`.
        (0x1_4043_5cb0, tell_scripts as _),
        (0x1_40dc_5fd0, tell_put_on as _),
        (0x1_40e2_0a60, tell_asked as _),
        (0x1_40e7_9aa0, tell_weapon_changed as _),
        // `AIProcess::SetCurrentAmmo`, `EquippedWeaponData`, and its sounds.
        (0x1_40e7_05d0, load as _),
        (0x1_40e6_eaf0, make_weapon_data as _),
        (0x1_40e6_f680, nothing as _),
        // `Actor::HandleItemEquip`, `ResetDamagePerSecond`, `InterruptAttack`, `IsAttacking`, `IsCrippled`.
        (0x1_40d7_eb20, change_animations as _),
        (0x1_40df_e930, change_damage as _),
        (0x1_40df_d2e0, stop_attack as _),
        (0x1_40e0_0a20, attacks as _),
        (0x1_40df_7870, crippled as _),
        // `ActorUtils::InCanUseForCombatFurniture`, `PowerArmor::QActorInPowerArmor`, the light of the Pip-Boy.
        (0x1_40ca_6ce0, fights_from_furniture as _),
        (0x1_409c_c980, is_in_power_armor as _),
        (0x1_40eb_93f0, shines as _),
        (0x1_40eb_9380, light_off as _),
        // `SendUIMessage::SendInventoryUpdateMessage`, `SendHUDMessage::ShowHUDMessage`.
        (0x1_412b_9820, list_anew as _),
        (0x1_40ae_1e90, say as _),
        // `MagicTarget::Dispel`, `Actor::CheckEquipWornEnchantment`, `CanCastWornEnchantment`.
        (0x1_40c6_b2c0, end_magic as _),
        (0x1_40e1_2740, begin_magic as _),
        (0x1_40e1_2560, magic_works as _),
        // `Actor::RefreshEquippedActorValueCharge`, `RefreshItemCharge`, `SetSelectedSpell`.
        (0x1_40e1_2790, weapon_ready as _),
        (0x1_40e1_54c0, weapon_done as _),
        (0x1_40e1_3c90, nothing as _),
        // `PlayerCharacter::UpdateLoadedAmmoRefCount`, `AIProcess::SetTracerCounter`, `ClearCurrentAmmoCount`.
        (0x1_40eb_a8c0, count_stand_ins as _),
        (0x1_40e3_c910, nothing as _),
        (0x1_4126_fec0, nothing as _),
        // `IAnimationGraphManagerHolder::SetGraphVariable`, `PlayerCharacter::RefreshMagicForUI`.
        (0x1_4081_d410, nothing as _),
        (0x1_40eb_8b40, nothing as _),
        (0x1_40eb_19a0, nothing as _),
        // `Actor::PlaySoundByEditorName`, and the tasks for models of what is held.
        (0x1_40da_9780, hear_lamp as _),
        (0x1_40d5_af30, show_weapon as _),
        (0x1_40d5_b220, show as _),
        (0x1_40d5_b320, show as _),
        (0x1_40d5_b030, hide_weapon as _),
        (0x1_40db_b0d0, hide as _),
        (0x1_4040_a190, hide as _),
        // `ModelLoader::IsReferenceQueued`, `AIProcess::Set3DUpdateFlag` and `Get3DUpdateFlag`.
        (0x1_400e_4680, nothing as _),
        (0x1_40e7_4920, change_body as _),
        (0x1_40e7_4980, nothing as _),
        // `BipedAnim::RemovePart`, `TESNPC::GetSkin`.
        (0x1_401b_e520, hide_armor as _),
        (0x1_405b_4f50, skin as _),
        // `PowerArmor::HandleAddWornItem`, `HandleUnequipArmor`, `ReEquipArmor`.
        (0x1_409c_be90, add_power_armor as _),
        (0x1_409c_c610, remove_power_armor as _),
        (0x1_409c_b8b0, power_armor_again as _),
        // `Actor::ForceUpdateCachedMovementType`, `InitLightingPropertyPtr`, `IsRefractive`, `Get3D`.
        (0x1_40db_7dd0, change_weight as _),
        (0x1_40d7_0870, nothing as _),
        (0x1_40e1_0e50, nothing as _),
        (0x1_4040_5e50, nothing as _),
        // `TESObjectREFR::GetEditorDead`, `BSUtilities::GetObjectByName`, `FlagRestartMagicShaderForActor`.
        (0x1_403f_3ae0, nothing as _),
        (0x1_41c9_3980, nothing as _),
        (0x1_40dd_9750, nothing as _),
        // `PlayerCharacter::CheckPoisonWeapon`, `Actor::Eat`.
        (0x1_40ea_0e40, poison as _),
        (0x1_40e1_2040, eat as _),
        // `TESObjectREFR::AddInventoryItem`.
        (0x1_403f_bb00, add as _),
        // Messages that wait, menus and sounds.
        (0x1_40ec_2130, nothing as _),
        (0x1_40ec_2180, nothing as _),
        (0x1_4204_2160, nothing as _),
        (0x1_412b_e320, nothing as _),
        (0x1_41ac_9a70, nothing as _),
        (0x1_41ac_d290, nothing as _),
        (0x1_41ac_cf10, nothing as _),
        // What tells menus that inventories and favorites changed.
        (0x1_401a_3f70, nothing as _),
        (0x1_401a_4050, nothing as _),
        (0x1_401a_4fd0, nothing as _),
        (0x1_40d6_0120, nothing as _),
        // `QueuedItem::QueueFiles`, `QueuedFile::GetAllChildrenFinished`.
        (0x1_40e8_5c20, read_models as _),
        // `TESModelDB::QueueTextureSet`, `BSModelDB::QueuedHandles::AddRequest`.
        (0x1_4013_73a0, nothing as _),
        (0x1_41c8_e510, nothing as _),
        (0x1_41ca_7d20, are_read as _),
        // `ActorEquipManager::UseObject`, and `MagicItem::Preload` and `Unload`.
        (0x1_40e1_d100, use_with_animation as _),
        // What decides which weapon is the best.
        (0x1_4003_08d0, has_these_animations as _),
        (0x1_4003_09c0, has_any_animations as _),
        (0x1_4065_f920, judge as _),
        (0x1_4089_ef90, nothing as _),
        // `BGSSaveLoadGame::GetChange`, which is asked whether somebody changed what the dead have.
        (0x1_40cd_cf40, was_changed as _),
        // `IOManager::TryCancelTask`.
        (0x1_41ca_35a0, nothing as _),
        // What something weighs and costs: `GetDifficultyLevel`, the stimpak, the repair kit, and the cost of magic.
        (0x1_40eb_06b0, nothing as _),
        (0x1_4066_6520, nothing as _),
        (0x1_4066_6540, nothing as _),
        (0x1_4007_8da0, no_cost as _),
        // What lets go of things: `DropItemIntoWorld`, events of scripts, messages, and what references get.
        (0x1_403f_a580, put_into_world as _),
        (0x1_4043_5500, nothing as _),
        (0x1_4043_7f20, nothing as _),
        (0x1_4043_74f0, nothing as _),
        (0x1_40ae_1250, nothing as _),
        (0x1_40ae_1380, nothing as _),
        (0x1_40ae_1280, nothing as _),
        (0x1_4009_6330, nothing as _),
        (0x1_403f_85b0, nothing as _),
        (0x1_4047_f0b0, nothing as _),
        (0x1_4047_f0e0, nothing as _),
        (0x1_403a_f7b0, nothing as _),
        (0x1_405a_2560, nothing as _),
        (0x1_403b_3220, owner_of_place as _),
        (0x1_40ec_2230, nothing as _),
        (0x1_4048_2d70, nothing as _),
        (0x1_4040_1970, nothing as _),
        (0x1_4040_0470, nothing as _),
        (0x1_40e9_f180, nothing as _),
        (0x1_40df_d140, nothing as _),
        // `AIProcess::GetWeaponBone`, `Actor::IsStartingAttack`, `TESFurniture::CanUseForCombat`, the event of a blow.
        (0x1_40e7_0ef0, nothing as _),
        (0x1_40e0_0b50, starts as _),
        (0x1_4031_5370, fights_from_furniture as _),
        (0x1_40e7_53a0, furniture as _),
        (0x1_40de_d480, disarmed as _),
        // What picking up does with what lay there, and with those who were after it. Nobody is a thief here.
        (0x1_401f_3b50, nothing as _),
        (0x1_403f_9380, nothing as _),
        (0x1_4047_f770, so as _),
        (0x1_40f0_69f0, nothing as _),
        (0x1_40d5_93a0, nothing as _),
        (0x1_407e_d840, nothing as _),
        (0x1_407e_7480, nothing as _),
        (0x1_4040_eff0, nothing as _),
        // `Actor::PerformAction`.
        (0x1_40e0_4fb0, change_gun as _),
        // `BGSSaveLoadGame::RemoveChanges`, for what is made from parts.
        (0x1_40cd_d070, nothing as _),
    ];
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
        unsafe { game.replace(address, function) };
    }
}

/// The functions that somebody has in their table, by their place in it.
pub const OWN: [(usize, *const ()); 10] = [
    (0x7f0, fights as *const ()),
    (0x190, itself as *const ()),
    (0x488, race as *const ()),
    (0x368, remove as *const ()),
    (0x600, is_dead as *const ()),
    (0x630, hear as *const ()),
    (0x778, count_ammo as *const ()),
    (0x8c8, eat as *const ()),
    (0x68, nothing as *const ()),
    (0x740, nothing as *const ()),
];
