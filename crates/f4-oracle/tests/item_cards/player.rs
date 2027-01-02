//! The player who looks at things, and what the player and a container have.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{CString, c_char, c_void},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
};

use f4_core::{
    formulas::{items::Condition, trade::EnchantedValue},
    random::Random,
};
use f4_forms::{
    Form, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::DamageType,
    component::Component,
    condition::Conditions,
    equipment::Ammo,
    instance::{Assembly, Attached, Buildable, MadeArmor, MadeWeapon},
    magic::{AppliedEffect, Enchantment, MagicEffect},
    part::Part,
};
use f4_gameplay::{
    inventory::{
        Inventory, Marks, Particulars, Stack,
        stack::UniqueNumber,
        worth::{self, Carried, PriceRules, WeightRules},
    },
    magic::{Effect, Strength},
};
use f4_oracle::game::{Game, game};
use f4_ui::items::{Judge, KnownForms, Object, Thing, Worn};
use f4_world::{
    item::NameSource,
    ownership::{Owner, Who},
};

use super::{
    Address, call,
    loaded::{Loaded, all_forms, form_of_number},
    locked, read,
    values::replace_scaleform,
    write, zeros,
};

/// Places of perks, by their numbers.
mod place {
    pub const STEAL_WORN: u32 = 0x3d;
    pub const PLANT: u32 = 0x92;
    pub const ENCHANTMENT: u32 = 0x1d;
    pub const ADDED_DAMAGE: u32 = 0x23;
    pub const ARMOR: u32 = 0x55;
    pub const DAMAGE_TYPE: u32 = 0x5d;
}

/// What differs from one look to the next, for both.
pub static IS_IN_POWER_ARMOR: AtomicBool = AtomicBool::new(false);
pub static IS_AT_POWER_ARMOR: AtomicBool = AtomicBool::new(false);
pub static HAS_LOADED_THINGS: AtomicBool = AtomicBool::new(false);
/// Whether perks let the player put grenades into pockets.
pub static HAS_PERK_TO_PLANT: AtomicBool = AtomicBool::new(false);
/// The bits of the actor value for armor.
pub static ARMOR_FACTOR: AtomicU32 = AtomicU32::new(0);

/// A number that looks like chance.
pub fn mixed(numbers: &[u32]) -> u32 {
    numbers.iter().fold(0x811c_9dc5, |sum, number| (sum ^ number).wrapping_mul(0x0100_0193).rotate_left(11))
}

/// What perks multiply something by.
fn factor(place: u32, one: FormId, other: FormId) -> f32 {
    [1.0, 1.1, 0.5, 2.25, 1.0, 0.0][mixed(&[place, one.0, other.0]) as usize % 6]
}

fn id_of(form: Address) -> FormId {
    FormId(if form == 0 { 0 } else { read(form, 0x14) })
}

/// A `BGSObjectInstance`.
#[repr(C)]
struct Instance {
    form: Address,
    data: Address,
}

impl Instance {
    /// The numbers of a weapon with its parts.
    fn weapon(&self) -> Address {
        /// Where a weapon has the numbers without parts.
        const WITHOUT_PARTS: usize = 0x198;
        if self.data == 0 { self.form + WITHOUT_PARTS } else { self.data }
    }
}

// How strong weapons are. The numbers only have to depend on what the game gives.
fn damage_of(id: FormId, damage: u16, ammo: FormId, health: f32) -> f32 {
    f32::from(damage) * 1.3 + health * 10.0 + (id.0 % 7) as f32 - (ammo.0 % 11) as f32
}

fn rate_of(id: FormId, speed: f32) -> f32 {
    speed * 60.0 + (id.0 % 5) as f32
}

fn range_of(id: FormId, range: [f32; 2]) -> f32 {
    range[0] * 0.1 + range[1] * 0.07 + (id.0 % 3) as f32
}

fn accuracy_of(id: FormId, bonus: u8) -> f32 {
    f32::from(bonus) * 0.3 + (id.0 % 13) as f32
}

extern "win64" fn damage(weapon: &Instance, ammo: Address, health: f32) -> f32 {
    // Ammunition can be without a weapon.
    let own = if weapon.form == 0 { 0 } else { read(weapon.weapon(), 0x132) };
    damage_of(id_of(weapon.form), own, id_of(ammo), health)
}

/// How much damage ammunition does without a weapon.
pub fn damage_of_ammo(ammo: FormId, health: Option<f32>) -> f32 {
    damage_of(FormId(0), 0, ammo, health.unwrap_or(-1.0))
}

extern "win64" fn rate(form: Address, data: Address) -> f32 {
    rate_of(id_of(form), read(Instance { form, data }.weapon(), 0xc8))
}

extern "win64" fn range(weapon: &Instance) -> f32 {
    range_of(id_of(weapon.form), read(weapon.weapon(), 0xd0))
}

extern "win64" fn accuracy(weapon: &Instance, _: u32) -> f32 {
    accuracy_of(id_of(weapon.form), read(weapon.weapon(), 0x136))
}

/// Whether perks let the player take something that somebody wears.
pub fn can_steal_worn(id: FormId) -> bool {
    mixed(&[id.0]).is_multiple_of(2)
}

/// `BGSEntryPoint::HandleEntryPoint`, whose last argument is the number that perks change.
unsafe extern "win64" fn ask_perks(
    place: u32,
    _: Address,
    one: &Instance,
    second: Address,
    third: Address,
    fourth: Address,
) {
    if place == place::STEAL_WORN {
        // The second one is the thing.
        write(third, 0, f32::from(u8::from(can_steal_worn(id_of(read(second, 0))))));
        return;
    }
    if place == place::PLANT {
        write(second, 0, f32::from(u8::from(HAS_PERK_TO_PLANT.load(Relaxed))));
        return;
    }
    let (other, number) = match place {
        place::ENCHANTMENT | place::ADDED_DAMAGE => (FormId(0), third),
        place::ARMOR => (FormId(0), second),
        // The second one is the kind of damage.
        place::DAMAGE_TYPE => (id_of(read(second, 0)), fourth),
        _ => panic!("nobody asks perks about {place:#x}"),
    };
    write(number, 0, read::<f32>(number, 0) * factor(place, id_of(one.form), other));
}

fn strength_of(magic: FormId, effect: FormId, magnitude: f32, duration: u32) -> [f32; 2] {
    let kind = mixed(&[magic.0, effect.0]);
    [magnitude * 1.5 + (kind % 3) as f32, if kind.is_multiple_of(4) { 0.0 } else { duration as f32 * 0.5 }]
}

/// `nsStatsMenuUtils::GetEffectDisplayInfo`.
extern "win64" fn strength(magic: Address, effect: Address, magnitude: &mut f32, duration: &mut f32) {
    let setting = id_of(read(effect, 0x10));
    [*magnitude, *duration] = strength_of(id_of(magic), setting, read(effect, 0), read(effect, 8));
}

fn holds(function: u16) -> bool {
    !mixed(&[function.into()]).is_multiple_of(3)
}

/// `TESCondition::IsTrue`. The first condition decides.
extern "win64" fn is_true(conditions: Address, _: Address, _: Address) -> bool {
    let first: Address = read(conditions, 0);
    first == 0 || holds(read(first, 0x18))
}

fn is_looked_for(id: FormId) -> bool {
    mixed(&[id.0]).is_multiple_of(3)
}

extern "win64" fn is_tagged(_: Address, object: Address) -> bool {
    is_looked_for(id_of(object))
}

extern "win64" fn is_in_power_armor(_: Address) -> bool {
    IS_IN_POWER_ARMOR.load(Relaxed)
}

/// `UI::GetMenuOpen`, which is asked for the workbench.
extern "win64" fn is_menu_open(_: Address, _: Address) -> bool {
    IS_AT_POWER_ARMOR.load(Relaxed)
}

/// The function of the player that gives an actor value.
extern "win64" fn actor_value(_: Address, _: Address) -> f32 {
    f32::from_bits(ARMOR_FACTOR.load(Relaxed))
}

/// Whether all things are as heavy for the player as they are. Otherwise the game can ask about the wrong stack.
pub static FEELS_WEIGHT: AtomicBool = AtomicBool::new(false);

fn load_of(id: FormId, weight: f32, is_worn: bool) -> f32 {
    if FEELS_WEIGHT.load(Relaxed) {
        weight
    } else if is_worn {
        weight * 0.5
    } else {
        weight * [1.0, 0.9][(id.0 % 2) as usize]
    }
}

/// The function of the player that says how heavy something feels.
extern "win64" fn load(_: Address, object: Address, stack: Address, weight: f32, _: Address) -> f32 {
    load_of(id_of(object), weight, read::<u16>(stack, 0x24) & 0b111 != 0)
}

/// What magic costs in these tests, as how strong it is is not part of them.
pub fn magic_cost(id: FormId) -> f32 {
    (id.0 % 97) as f32 * 0.75
}

extern "win64" fn cost(magic: Address, _: Address) -> f32 {
    magic_cost(id_of(magic))
}

extern "win64" fn difficulty(_: Address) -> i32 {
    2
}

/// How many shots are in what a quest needs, by which the game knows it here.
pub const ROUNDS_FOR_QUEST: u32 = 77;

/// The same for what is not to be taken out of pockets, and for what stands for a thing in the world.
const ROUNDS_SAFE: u32 = 78;
const ROUNDS_REFERENCE: u32 = 79;

/// How many shots a list of extra data of the game says.
fn rounds(extra: Address) -> Option<u32> {
    const ROUNDS: u8 = 0x6a;
    let mut next: Address = if extra == 0 { 0 } else { read(extra, 8) };
    while next != 0 {
        if read::<u8>(next, 0x12) == ROUNDS {
            return Some(read(next, 0x18));
        }
        next = read(next, 8);
    }
    None
}

/// `ExtraDataList::HasQuestObjectAlias`.
extern "win64" fn is_needed_by_quest(extra: Address) -> bool {
    rounds(extra) == Some(ROUNDS_FOR_QUEST)
}

/// Asks the names in quests whether all let the thing be taken out of pockets.
extern "win64" fn ask_names(extra: Address, all_let: Address) {
    write(all_let, 8, rounds(extra) != Some(ROUNDS_SAFE));
}

/// Whether any stack has such extra data, which is only asked about the reference of a thing.
extern "win64" fn has_extra(item: Address, kind: u32) -> bool {
    assert_eq!(kind, 0x1c);
    let mut stack: Address = read(item, 8);
    while stack != 0 {
        if rounds(read(stack, 0x18)) == Some(ROUNDS_REFERENCE) {
            return true;
        }
        stack = read(stack, 0x10);
    }
    false
}

/// Whether whoever owns the container lets the player take things of this price.
pub fn owner_allows(owner: Option<FormId>, price: i32) -> bool {
    !mixed(&[owner.map_or(0, |owner| owner.0), u32::from(price > 50)]).is_multiple_of(3)
}

extern "win64" fn is_allowed(_: Address, owner: Address, price: i32) -> bool {
    // Nobody in particular owns the containers here.
    let owner = Some(id_of(owner)).filter(|owner| locked(&KNOWN_OWNERS).contains(owner));
    owner_allows(owner, price)
}

/// The first of the forms that things can belong to.
pub fn known_owners(count: usize) -> Vec<FormId> {
    locked(&KNOWN_OWNERS)[..count].to_vec()
}

/// Forms that things can belong to here. The game does not look at what they are.
static KNOWN_OWNERS: Mutex<Vec<FormId>> = Mutex::new(Vec::new());

/// What parts are as long as nobody uses them.
static LOOSE_PARTS: OnceLock<BTreeSet<FormId>> = OnceLock::new();

/// What parts say about themselves, by their numbers. The game reads this from the plugin whenever it needs it.
static DESCRIPTIONS: OnceLock<BTreeMap<FormId, CString>> = OnceLock::new();

/// `TESDescription::Get`.
extern "win64" fn describe(description: Address, text: Address, _: Address) {
    /// Where a part has its description.
    const PLACE: usize = 0x30;
    /// `BSString::Set`.
    const SET: usize = 0x1_4004_4040;
    let id = id_of(description - PLACE);
    let Some(words) = DESCRIPTIONS.get().and_then(|texts| texts.get(&id)) else { return };
    // SAFETY: the signature is that of the original, which the game has at this address. It copies the text.
    unsafe {
        let set: unsafe extern "win64" fn(Address, *const c_char, u32) = std::mem::transmute(SET);
        set(text, words.as_ptr(), 0);
    }
}

/// How fast one swings weapons. The game keeps that by the numbers of weapons, which they only get later here.
static MELEE_SPEEDS: OnceLock<BTreeMap<FormId, u32>> = OnceLock::new();

/// `TESObjectWEAP::GetMeleeAttackSpeed`.
extern "win64" fn melee_speed(weapon: Address) -> u32 {
    MELEE_SPEEDS.get().and_then(|speeds| speeds.get(&id_of(weapon))).copied().expect("the speed of each weapon")
}

/// What a stand-in for a menu or for somebody who hears of changes does.
extern "win64" fn nothing() -> usize {
    0
}

/// Where the game has the player.
const PLAYER: usize = 0x1_45aa_4388;

/// Does something with the forms, while the game has a player.
pub fn with_player(action: impl FnOnce(&'static Loaded, &Game, Address)) {
    /// Where the game has the object with all forms.
    const ALL_FORMS: usize = 0x1_458c_f080;
    const HAS_NO_NUMBER: usize = 0x6fa;
    const SIZE: usize = 0x1000;
    /// Where the player has the table of functions for actor values.
    const VALUES: usize = 0x58;

    let mut game = game();
    FEELS_WEIGHT.store(false, Relaxed);
    replace_scaleform(&mut game);
    let loaded = Loaded::of(&mut game);
    super::moves::prepare(&mut game, loaded);
    super::menus::prepare(&mut game);
    *locked(&KNOWN_OWNERS) = loaded.forms.keywords.iter().map(|form| form.id).take(3).collect();
    DESCRIPTIONS.get_or_init(|| {
        let described = |part: &Form<Part>| Some((part.id, CString::new(part.data.description.clone()?).unwrap()));
        loaded.forms.parts.iter().filter_map(described).collect()
    });
    MELEE_SPEEDS.get_or_init(|| loaded.forms.weapons.iter().map(|form| (form.id, form.data.melee_speed)).collect());
    let functions: [(usize, *const c_void); 21] = [
        (0x1_4034_d280, melee_speed as *const c_void),
        (0x1_4014_faf0, describe as *const c_void),
        (0x1_4066_1c40, damage as *const c_void),
        (0x1_4066_1e80, rate as *const c_void),
        (0x1_4066_1dd0, range as *const c_void),
        (0x1_4066_1eb0, accuracy as *const c_void),
        (0x1_4056_0d00, ask_perks as *const c_void),
        (0x1_40bc_4c60, strength as *const c_void),
        (0x1_4072_af80, is_true as *const c_void),
        // `FavoritesManager::IsComponentFavorite` and `DoesItemProvideComponentForFavoritedItem`.
        (0x1_4127_0710, is_tagged as *const c_void),
        (0x1_4127_07b0, is_tagged as *const c_void),
        // `PowerArmor::QActorInPowerArmor`.
        (0x1_409c_c980, is_in_power_armor as *const c_void),
        (0x1_4204_2160, is_menu_open as *const c_void),
        // `MagicItem::GetCost` and `PlayerCharacter::GetDifficultyLevel`.
        (0x1_4007_8da0, cost as *const c_void),
        (0x1_40eb_06b0, difficulty as *const c_void),
        (0x1_4009_89a0, is_needed_by_quest as *const c_void),
        // `ExtraDataList::ForEachAliasInExtraInstanceArray`, `BGSInventoryItem::HasExtra`, and whom things belong to:
        // `PlayerCharacter::IsFriendAnOwner` and `TESObjectREFR::GetOwner`, for a container.
        (0x1_4009_87f0, ask_names as *const c_void),
        (0x1_401a_6d20, has_extra as *const c_void),
        (0x1_40eb_7620, is_allowed as *const c_void),
        // Whether something is the stimpak or the kit for robots, which weigh nothing.
        (0x1_4066_6520, nothing as *const c_void),
        (0x1_4066_6540, nothing as *const c_void),
    ];
    for (address, function) in
        functions.into_iter().chain(super::lists::replacements()).chain(super::held::replacements())
    {
        // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
        unsafe { game.replace(address, function) };
    }
    let table = vec![nothing as *const () as usize; 0x200].leak();
    /// The place of `AdjustItemWeight` in the table of functions.
    const ADJUST_WEIGHT: usize = 0x3c8 / 8;
    table[ADJUST_WEIGHT] = load as *const () as usize;
    let values = vec![actor_value as *const () as usize; 16].leak();
    let player = zeros(SIZE);
    write(player, 0, table.as_ptr());
    write(player, 0x1a, 0x41_u8);
    write(player, 0x28, 1_u32);
    write(player, VALUES, values.as_ptr());
    write(player, 0xf8, make_list(&game));

    set_known_forms(&game, loaded);
    let has_no_number = game.thread_local::<bool>(HAS_NO_NUMBER);
    // SAFETY: the game has pointers and a byte of this thread there, and the objects have what the functions here read.
    unsafe {
        *has_no_number = true;
        *game.global::<Address>(ALL_FORMS) = all_forms();
        *game.global::<Address>(PLAYER) = player;
    }
    action(loaded, &game, player);
    // SAFETY: as above.
    unsafe {
        *has_no_number = false;
        *game.global::<Address>(ALL_FORMS) = 0;
        *game.global::<Address>(PLAYER) = 0;
    }
}

/// Lets the game have the same default objects as the port.
fn set_known_forms(game: &Game, loaded: &Loaded) {
    /// Where a default object has its form.
    const FORM: usize = 0x20;
    let known = KnownForms::find(&loaded.forms);
    let [junk_jet, syringer] = known.loaded_ammo;
    let objects = [
        (0x1_458d_e970, known.power_armor.map(|label| label.id)),
        (0x1_458d_e8c8, known.battery.map(|label| label.id)),
        (0x1_458e_32e0, known.syringer_ammo.map(|label| label.id)),
        (0x1_458e_3270, known.not_junk_jet_ammo.map(|label| label.id)),
        (0x1_458e_3238, junk_jet.map(|ammo| ammo.id)),
        (0x1_458e_32a8, syringer.map(|ammo| ammo.id)),
        (0x1_459d_7410, known.featured.map(|label| label.id)),
        (0x1_459d_c5e0, known.not_for_player.map(|label| label.id)),
        (0x1_459d_cd88, known.shows_worn.map(|label| label.id)),
    ];
    for (object, form) in objects {
        let form = form.unwrap_or_else(|| panic!("the owner's plugins have no default object for {object:#x}"));
        // SAFETY: the game has a pointer to a form there.
        unsafe { *game.global::<Address>(object + FORM) = loaded.address(form) };
    }
}

/// The player as the port sees them.
pub struct Player<'a> {
    pub forms: &'a Forms,
    pub own: &'a Inventory,
}

impl Judge for Player<'_> {
    fn damage(&self, weapon: &MadeWeapon<'_>, health: Option<f32>) -> f32 {
        let ammo = weapon.stats.ammo.and_then(|ammo| self.forms.get(ammo)).map_or(FormId(0), |ammo| ammo.id);
        // The game says -1 for what was never anything but whole.
        damage_of(weapon.form.id, weapon.stats.damage, ammo, health.unwrap_or(-1.0))
    }

    fn rate(&self, weapon: &MadeWeapon<'_>) -> f32 {
        rate_of(weapon.form.id, weapon.stats.speed)
    }

    fn range(&self, weapon: &MadeWeapon<'_>) -> f32 {
        range_of(weapon.form.id, weapon.stats.range)
    }

    fn accuracy(&self, weapon: &MadeWeapon<'_>) -> f32 {
        accuracy_of(weapon.form.id, weapon.stats.accuracy_bonus)
    }

    fn added_damage_factor(&self, weapon: &MadeWeapon<'_>) -> f32 {
        factor(place::ADDED_DAMAGE, weapon.form.id, FormId(0))
    }

    fn damage_type_factor(&self, weapon: &MadeWeapon<'_>, kind: Link<DamageType>) -> f32 {
        factor(place::DAMAGE_TYPE, weapon.form.id, kind.id)
    }

    fn enchantment_strength(&self, enchantment: Link<Enchantment>, magnitude: f32) -> f32 {
        magnitude * factor(place::ENCHANTMENT, enchantment.id, FormId(0))
    }

    fn armor_factor(&self) -> f32 {
        f32::from_bits(ARMOR_FACTOR.load(Relaxed))
    }

    fn armor_bonus(&self, _: &MadeArmor<'_>, health: f32) -> f32 {
        // Nothing has the label for the chest here, as the game has no form for it.
        Condition::default().armor_factor(health, false)
    }

    fn armor_rating(&self, armor: &MadeArmor<'_>, rating: f32) -> f32 {
        rating * factor(place::ARMOR, armor.form.id, FormId(0))
    }

    fn is_in_power_armor(&self) -> bool {
        IS_IN_POWER_ARMOR.load(Relaxed)
    }

    fn shots(&self, ammo: Link<Ammo>) -> u32 {
        self.own.count(ammo.id)
    }

    fn has_loaded_things(&self) -> bool {
        HAS_LOADED_THINGS.load(Relaxed)
    }

    fn is_affected(&self, effect: &AppliedEffect, base: &MagicEffect) -> bool {
        let all_hold = |conditions: &Conditions| conditions.0.first().is_none_or(|first| holds(first.function));
        all_hold(&effect.conditions) && all_hold(&base.conditions)
    }

    fn changed_value(&self, effect: &AppliedEffect) -> Option<Link<ActorValue>> {
        Effect::new(effect, self.forms)?.value.map(|value| Link::new(value.id))
    }

    fn effect(&self, magic: FormId, effect: &AppliedEffect, _: &MagicEffect) -> [f32; 2] {
        strength_of(magic, effect.effect.id, effect.magnitude, effect.duration)
    }

    fn description(&self, effect: &AppliedEffect, [magnitude, duration]: [f32; 2]) -> String {
        let effect = Effect::new(effect, self.forms).unwrap();
        effect.description(Some(Strength { magnitude, duration }), self.forms)
    }

    fn is_tagged(&self, component: Link<Component>) -> bool {
        is_looked_for(component.id)
    }
}

/// Whether the player looks for a thing.
pub fn is_wanted(object: FormId) -> bool {
    is_looked_for(object)
}

/// An empty list of things of the game.
fn make_list(game: &Game) -> Address {
    const NO_OWNER: u32 = 0;
    call!(game, 0x1_401a_b0e0, fn(Address, Address, &u32) -> Address, zeros(0x80), 0, &NO_OWNER)
}

/// The things that somebody has, as the port and the game have them.
pub struct Both {
    pub ours: Inventory,
    /// The `BGSInventoryList`.
    pub theirs: Address,
}

impl Both {
    pub fn new(game: &Game) -> Self {
        Self { ours: Inventory::default(), theirs: make_list(game) }
    }

    pub fn add(&mut self, object: FormId, stack: Stack, loaded: &Loaded, game: &Game) {
        let form = loaded.address(object);
        let Stack { count, marks, particulars } = &stack;
        let extra = make_particulars(game, particulars, form);
        call!(
            game,
            0x1_401a_b460,
            fn(Address, Address, u32, Address, u16),
            self.theirs,
            form,
            *count,
            extra,
            marks.bits()
        );
        self.ours.add(object, stack, &loaded.forms);
    }

    /// The `BGSInventoryItem` at a place.
    pub fn item(&self, place: usize) -> Address {
        const SIZE: usize = 0x10;
        assert!(place < read::<u32>(self.theirs, 0x68) as usize);
        read::<Address>(self.theirs, 0x58) + place * SIZE
    }

    /// The things as menus of the port get them.
    /// Whom a thing belongs to.
    pub fn owner(&self, thing: &Thing<'_>) -> Option<FormId> {
        let held = self.ours.held().iter().find(|held| held.object() == thing.object.id()).unwrap();
        held.stacks()[usize::from(thing.stack)].particulars.ownership.owner.map(|owner| match owner.who {
            Who::Base(base) => base.id,
            Who::Actor(_) => panic!("nobody here has things of actors"),
        })
    }

    pub fn things<'a>(&'a self, forms: &'a Forms) -> Vec<Thing<'a>> {
        let stacks = self.ours.held().iter().flat_map(|held| {
            let object = held.object();
            held.stacks().iter().enumerate().map(move |(place, stack)| thing(object, place, stack, forms))
        });
        stacks.collect()
    }
}

fn thing<'a>(id: FormId, place: usize, stack: &'a Stack, forms: &'a Forms) -> Thing<'a> {
    let Stack { count, marks, particulars } = stack;
    let object = Object::find(forms, id).unwrap();
    let carried = Carried::find(forms, id).unwrap();
    let name = match particulars.item.name.as_ref().map(|name| &name.source) {
        Some(NameSource::Written(name)) => name.to_string(),
        _ if object.title().is_empty() => "[Missing Name]".to_owned(),
        _ => object.title().to_owned(),
    };
    let weight = carried.weight(particulars.assembly.as_ref(), &WeightRules::default(), forms).max(0.0);
    let (condition, enchanted) = (Condition::default(), EnchantedValue::default());
    let rules =
        PriceRules { condition: &condition, enchanted: &enchanted, magic_cost: &magic_cost, deal: &|price| price };
    Thing {
        object,
        stack: place as u16,
        count: *count,
        item: &particulars.item,
        assembly: particulars.assembly.as_ref(),
        worn: Worn::from_bits_truncate(marks.bits() as u8),
        is_worn_again: marks.contains(Marks::WEAR_AGAIN),
        is_temporary: marks.contains(Marks::IS_TEMPORARY),
        is_needed_by_quest: particulars.item.rounds == Some(ROUNDS_FOR_QUEST),
        is_safe_from_thieves: particulars.item.rounds == Some(ROUNDS_SAFE),
        has_reference: particulars.item.rounds == Some(ROUNDS_REFERENCE),
        is_loose_part: LOOSE_PARTS
            .get_or_init(|| forms.parts.iter().filter_map(|part| Some(part.data.loose_item?.id)).collect())
            .contains(&id),
        name: name.into(),
        weight,
        load: load_of(id, weight, stack.is_worn()),
        price: worth::price(carried, particulars, &rules, forms),
    }
}

/// A new list of extra data of the game that says the same.
fn make_particulars(game: &Game, particulars: &Particulars, form: Address) -> Address {
    let list = call!(game, 0x1_4008_0750, fn(Address) -> Address, zeros(0x28));
    let item = &particulars.item;
    if let Some(health) = item.health() {
        call!(game, 0x1_4008_6ec0, fn(Address, f32), list, health);
    }
    if let Some((magic, charge)) = item.enchantment {
        let magic = form_of_number(magic.id.0);
        call!(game, 0x1_4009_8ec0, fn(Address, Address, u16, bool), list, magic, charge, false);
    }
    if let Some(rounds) = item.rounds {
        call!(game, 0x1_4009_74c0, fn(Address, u32), list, rounds);
    }
    if let Some(key) = item.favorite_key {
        call!(game, 0x1_4008_a5e0, fn(Address, i8), list, key);
    }
    if let Some(name) = &item.name
        && let NameSource::Written(name) = &name.source
    {
        let name = [name.as_bytes(), &[0]].concat();
        call!(game, 0x1_4008_9440, fn(Address, *const u8), list, name.as_ptr());
    }
    if let Some(Owner { who: Who::Base(owner), is_no_crime }) = particulars.ownership.owner {
        let owner = form_of_number(owner.id.0);
        call!(game, 0x1_4008_6740, fn(Address, Address, bool), list, owner, is_no_crime);
    }
    if let Some(UniqueNumber { number, container }) = particulars.unique {
        call!(game, 0x1_4009_7c70, fn(Address, u16, u32), list, number, container.0);
    }
    if let Some(origin) = particulars.origin {
        // The numbers of references are those by which the game finds them here.
        call!(game, 0x1_4008_7cd0, fn(Address, &u32), list, &origin.0);
    }
    if let Some(assembly) = &particulars.assembly {
        let extra = call!(game, 0x1_4004_2480, fn(Address) -> Address, zeros(0x28));
        for &Attached { part, index, rank, is_disabled } in &assembly.parts {
            let part = form_of_number(part.id.0);
            call!(game, 0x1_4003_bf70, fn(Address, Address, u8, u8, bool), extra, part, index, rank, false);
            assert!(!is_disabled, "nobody makes such parts here");
        }
        call!(game, 0x1_4004_2fa0, fn(Address, Address) -> Address, list, extra);
        // `ExtraDataList::CreateInstanceData`.
        call!(game, 0x1_4008_a260, fn(Address, Address, bool) -> Address, list, form, false);
    }
    list
}

/// What something of this form can have of its own.
pub fn some_particulars(object: FormId, random: &mut Random, forms: &Forms) -> Particulars {
    static ENCHANTMENTS: Mutex<Vec<FormId>> = Mutex::new(Vec::new());
    let mut particulars = Particulars::default();
    let item = &mut particulars.item;
    // Armor of one kind has the same health here: the game mixes that up, which is a test of its own.
    let chance = if forms.armor.get(object).is_some() { mixed(&[object.0]) } else { random.below(120) };
    if chance.is_multiple_of(3) {
        item.set_health((chance % 40) as f32 * 0.05);
    }
    if random.below(5) == 0 {
        item.favorite_key = Some(random.below(5) as i8 - 1);
    }
    if random.below(8) == 0 {
        item.rounds = Some([ROUNDS_FOR_QUEST, ROUNDS_SAFE, ROUNDS_REFERENCE][random.below(3) as usize]);
    }
    if random.below(6) == 0 {
        item.rename(["Steel", "Old Friend", "zzz"][random.below(3) as usize]);
    }
    if random.below(4) == 0 {
        let all = locked(&KNOWN_OWNERS);
        let owner = Who::Base(Link::new(all[random.below(3) as usize]));
        particulars.ownership.owner = Some(Owner { who: owner, is_no_crime: false });
    }
    let equipment = forms.weapons.get(object).map(|form| &form.data.equipment);
    let equipment = equipment.or_else(|| forms.armor.get(object).map(|form| &form.data.equipment));
    let Some(equipment) = equipment else { return particulars };
    if random.below(4) == 0 {
        let mut all = locked(&ENCHANTMENTS);
        if all.is_empty() {
            *all = forms.enchantments.iter().map(|form| form.id).collect();
        }
        item.enchantment = Some((Link::new(all[random.below(all.len() as u32) as usize]), 10));
    }
    if random.below(3) > 0 && !equipment.attach_points.is_empty() {
        particulars.assembly = Some(some_assembly(object, random, forms));
    }
    particulars
}

fn some_assembly(object: FormId, random: &mut Random, forms: &Forms) -> Assembly {
    const IS_LEGENDARY: u32 = 1 << 4;
    let buildable = Buildable::find(forms, object).unwrap();
    let parts: Vec<_> = forms.parts.iter().filter(|part| part.data.target == Some(buildable.tag)).collect();
    let legendary: Vec<_> = parts.iter().filter(|part| part.flags & IS_LEGENDARY != 0).collect();
    let attached = |part: FormId, rank| Attached { part: Link::<Part>::new(part), index: 0, rank, is_disabled: false };
    let mut assembly = Assembly::default();
    for _ in 0..40 {
        let part = parts[random.below(parts.len() as u32) as usize];
        let labels = Carried::find(forms, object).unwrap().labels(Some(&assembly), forms).into_owned();
        if assembly.can_have(&part.data, buildable, &labels, forms) {
            assembly.attach(attached(part.id, 1 + random.below(3) as u8), buildable, forms);
        }
    }
    for _ in 0..random.below(3) {
        let part = legendary[random.below(legendary.len() as u32) as usize];
        if assembly.parts.iter().all(|other| other.part.id != part.id) {
            assembly.parts.push(attached(part.id, 1));
        }
    }
    assembly
}

/// Gives the player things that they wear: weapons and armor of all kinds.
pub fn dress(player: Address, random: &mut Random, loaded: &Loaded, game: &Game) -> Both {
    let forms = &loaded.forms;
    let mut both = Both::new(game);
    let weapons: Vec<_> = forms.weapons.iter().map(|form| form.id).collect();
    let armor: Vec<_> = forms.armor.iter().map(|form| form.id).collect();
    for _ in 0..random.below(9) {
        let all = if random.below(3) == 0 { &weapons } else { &armor };
        let object = all[random.below(all.len() as u32) as usize];
        let particulars = some_particulars(object, random, forms);
        // What is only held in another place than the first is a test of its own.
        let marks = Marks::from_bits_retain([0, 1, 3][random.below(3) as usize]);
        both.add(object, Stack { count: 1 + random.below(3), marks, particulars }, loaded, game);
    }
    let ammo: Vec<_> = forms.ammo.iter().filter(|_| random.below(3) == 0).collect();
    for ammo in ammo {
        both.add(ammo.id, Stack::new(1 + random.below(500), Particulars::default()), loaded, game);
    }
    write(player, 0xf8, both.theirs);
    both
}
