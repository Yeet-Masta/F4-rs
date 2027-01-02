//! The small list of a container in the HUD, with things of the owner's plugins: their order, its lines, and what
//! happens when the player takes one. When the list is there and what its buttons do is compared in `hud_rollover`.

use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{name::Name, random::Random};
use f4_forms::{
    Form, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::DamageType,
    equipment::{Ammo, Armor, WeaponKind},
};
use f4_forms::{
    component::Component,
    instance::{MadeArmor, MadeWeapon},
    magic::{AppliedEffect, Enchantment, MagicEffect},
};
use f4_gameplay::inventory::{Marks, Stack};
use f4_oracle::game::Game;
use f4_platform::input::{
    buttons::{Button, Device},
    event::Press,
};
use f4_ui::{
    hud::quick_container::{
        Deed, Inventory, Keeper, Kind, Now, Picked,
        opening::{Candidate, What},
        order::{Equipped, Gain, Piece, Shelf, Sought, best_core},
    },
    items::{
        Judge, KnownForms, Thing,
        list::{Entry, List},
        shown::{Shown, Viewer},
    },
    menus::container::{self, Acquired, Side},
};
use f4_world::ReferenceKey;
use slotmap::SlotMap;

use super::{
    Address, call,
    lists::{CONTAINER, PLAYER, entries_there, fill, with_references},
    loaded::Loaded,
    locked,
    moves::{self, DEEDS, IS_DEAD, LYING},
    player::{Both, Player, is_wanted, some_particulars},
    read, rounds, write, zeros,
};

/// What the game did besides what the menu does, each with how many deeds of the menu came before.
static OTHERS: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());
/// The form of the weapon that the player holds, or 0.
static HELD: AtomicUsize = AtomicUsize::new(0);

fn note(deed: String) {
    let before = locked(&DEEDS).len();
    locked(&OTHERS).push((before, deed));
}

/// `PlayerCharacter::ActivateReference`
extern "win64" fn use_container(_: Address, _: Address) -> bool {
    note("used".to_owned());
    true
}

/// Hears of `Actor::StealAlarm`, which the test of the menu replaces.
pub fn note_alarm(value: u32) {
    note(format!("alarm {value}"));
}

/// `CloseContainer`
extern "win64" fn close(_: Address) {
    note("closed".to_owned());
}

/// `PlayerCharacter::AddPlayerRemoveItemEvent`
extern "win64" fn lose(_: Address, object: Address, _: Address, _: Address, how: u32) {
    assert_eq!(how, 6);
    note(format!("lost {}", moves::id_of(object)));
}

/// `TESObjectREFR::DisableInputForPlayer`
extern "win64" fn lock_controls(_: Address, _: Address, _: u32) {
    note("locked".to_owned());
}

/// `Actor::GetCurrentWeapon`
extern "win64" fn held(_: Address, into: Address, _: Address) -> Address {
    write(into, 0, [HELD.load(Relaxed), 0]);
    into
}

/// `TESObjectREFR::GetEquippedObject`, which gives the form that is on a part of the body.
extern "win64" fn worn_on(_: Address, into: Address, part: u32, _: Address) -> Address {
    write(into, 0, [read::<Address>(BODY.load(Relaxed), 0x10 + part as usize * 0x58), 0]);
    into
}

/// The game's `BipedAnim` of the player.
static BODY: AtomicUsize = AtomicUsize::new(0);

/// The function of the player that gives a pointer to it.
extern "win64" fn body(_: Address, _: bool) -> Address {
    BODY.as_ptr().expose_provenance()
}

extern "win64" fn nothing() -> usize {
    0
}

/// What the game calls in place of its own functions. No other test here needs them.
pub fn replacements() -> [(usize, *const c_void); 7] {
    [
        (0x1_40ea_d140, use_container as *const c_void),
        (0x1_40a9_34b0, close as *const c_void),
        (0x1_40e9_f180, lose as *const c_void),
        (0x1_403f_7520, lock_controls as *const c_void),
        (0x1_40df_fd00, held as *const c_void),
        (0x1_403f_e2f0, worn_on as *const c_void),
        // `TESObjectREFR::MakeInventoryChanges`, as all have their lists already.
        (0x1_403f_c990, nothing as *const c_void),
    ]
}

/// Ammunition does damage by itself, if nobody says with which weapon.
pub fn damage_of_ammo(ammo: FormId) -> f32 {
    (ammo.0 % 23) as f32 * 0.5
}

/// The player as the game sees them when it sorts the list.
///
/// It rates all armor of a kind alike: with the parts of the one that is worn, if one is, and otherwise without any, and
/// with the health of the first one.
struct Sorting<'a> {
    player: Player<'a>,
    things: &'a [Thing<'a>],
}

impl Judge for Sorting<'_> {
    fn damage(&self, weapon: &MadeWeapon<'_>, health: Option<f32>) -> f32 {
        self.player.damage(weapon, health)
    }

    fn rate(&self, weapon: &MadeWeapon<'_>) -> f32 {
        self.player.rate(weapon)
    }

    fn range(&self, weapon: &MadeWeapon<'_>) -> f32 {
        self.player.range(weapon)
    }

    fn accuracy(&self, weapon: &MadeWeapon<'_>) -> f32 {
        self.player.accuracy(weapon)
    }

    fn added_damage_factor(&self, weapon: &MadeWeapon<'_>) -> f32 {
        self.player.added_damage_factor(weapon)
    }

    fn damage_type_factor(&self, weapon: &MadeWeapon<'_>, kind: Link<DamageType>) -> f32 {
        self.player.damage_type_factor(weapon, kind)
    }

    fn enchantment_strength(&self, enchantment: Link<Enchantment>, magnitude: f32) -> f32 {
        self.player.enchantment_strength(enchantment, magnitude)
    }

    fn armor_factor(&self) -> f32 {
        self.player.armor_factor()
    }

    fn armor_bonus(&self, armor: &MadeArmor<'_>, health: f32) -> f32 {
        self.player.armor_bonus(armor, health)
    }

    fn armor_rating(&self, armor: &MadeArmor<'_>, _: f32) -> f32 {
        let mut alike = self.things.iter().filter(|thing| thing.object.id() == armor.form.id).peekable();
        let first = alike.peek().unwrap();
        let health = first.item.health().filter(|health| *health > 1.0).unwrap_or(1.0);
        let factor = match self.armor_factor() {
            0.0 => 1.0,
            factor => factor,
        };
        let worn = alike.find(|thing| thing.is_worn()).and_then(|thing| thing.armor(self.player.forms));
        let rating = worn.map_or(armor.form.data.rating, |worn| worn.rating);
        let rating = (f32::from(rating) + self.armor_bonus(armor, health)) * factor;
        self.player.armor_rating(armor, rating.ceil() + 0.0)
    }

    fn is_in_power_armor(&self) -> bool {
        self.player.is_in_power_armor()
    }

    fn shots(&self, ammo: Link<Ammo>) -> u32 {
        self.player.shots(ammo)
    }

    fn has_loaded_things(&self) -> bool {
        self.player.has_loaded_things()
    }

    fn is_affected(&self, effect: &AppliedEffect, base: &MagicEffect) -> bool {
        self.player.is_affected(effect, base)
    }

    fn changed_value(&self, effect: &AppliedEffect) -> Option<Link<ActorValue>> {
        self.player.changed_value(effect)
    }

    fn effect(&self, magic: FormId, effect: &AppliedEffect, base: &MagicEffect) -> [f32; 2] {
        self.player.effect(magic, effect, base)
    }

    fn description(&self, effect: &AppliedEffect, strength: [f32; 2]) -> String {
        self.player.description(effect, strength)
    }

    fn is_tagged(&self, component: Link<Component>) -> bool {
        self.player.is_tagged(component)
    }
}

/// From so many kinds on, the list is sorted by name: the setting as the game has it.
const SORTS_BELOW: u32 = 15;

/// Where the `HUDQuickContainerDataModel` has what.
mod place {
    pub const CONTAINER: usize = 0xd0;
    pub const KIND: usize = 0xf4;
    pub const HAS_DROPPED: usize = 0xfa;
    pub const IS_USED: usize = 0xff;
    pub const INTERFACE: usize = 0x1b0;
    pub const FIRST: usize = 0x270;
    pub const CHOSEN: usize = 0x274;
    pub const WAS_USED: usize = 0x282;
}

/// A model whose list has to be made.
fn make_model() -> Address {
    let model = zeros(0x2a0);
    write(model, place::CONTAINER, [CONTAINER, CONTAINER]);
    write(model, place::INTERFACE + 0x58, CONTAINER);
    write(model, place::INTERFACE + 0x78, true);
    model
}

/// The forms that come early, for both.
fn sought(loaded: &Loaded, game: &Game) -> Sought {
    /// Where the game has the forms of both stimpaks and of the bobby pin.
    const FORMS: [usize; 3] = [0x1_459d_cbb0, 0x1_459d_cbe8, 0x1_459d_6f60];
    let sought = Sought::find(&loaded.forms);
    let [stimpak, better] = sought.stimpaks.map(|stimpak| stimpak.map(|stimpak| stimpak.id));
    let lockpick = sought.lockpick.map(|lockpick| lockpick.id);
    // The plugins name no super stimpak.
    assert!(stimpak.is_some() && better.is_none() && lockpick.is_some());
    for (address, id) in FORMS.into_iter().zip([stimpak, better, lockpick]) {
        // SAFETY: the game has pointers to forms there.
        unsafe { *game.global::<Address>(address) = id.map_or(0, |id| loaded.address(id)) };
    }
    sought
}

/// Things whose strength and price decide about their place: weapons and clothes. No plugin of
/// the game has a bow.
fn fill_with_arms(both: &mut Both, count: u32, can_wear: bool, random: &mut Random, loaded: &Loaded, game: &Game) {
    let forms = &loaded.forms;
    let weapons: Vec<_> = forms.weapons.iter().map(|form| form.id).collect();
    let clothes: Vec<_> = forms
        .armor
        .iter()
        .filter(|form| form.data.body_parts != 0 && form.data.rating == 0)
        .map(|form| form.id)
        .collect();
    for _ in 0..count {
        let of = [&weapons, &clothes][random.below(2) as usize];
        let object = of[random.below(of.len() as u32) as usize];
        let particulars = some_particulars(object, random, forms);
        let marks = Marks::from_bits_retain(u16::from(can_wear && random.below(3) == 0));
        both.add(object, Stack { count: 1, marks, particulars }, loaded, game);
    }
}

/// Dresses the player, and gives what they use to both.
fn equip(player: Address, random: &mut Random, loaded: &Loaded, game: &Game) -> Equipped {
    /// The damage and the price of the ammunition that the player uses.
    const AMMO: [usize; 2] = [0x1_45a6_6b78, 0x1_45a6_6b84];
    /// Where the player has the function for their body.
    const GET_BODY: usize = 0x508;
    let forms = &loaded.forms;
    // Half of the time it is only clothes, whose prices decide, as they all stop nothing.
    let only_clothes = random.below(2) == 0;
    let can_wear = |form: &&Form<Armor>| form.data.body_parts != 0 && !(only_clothes && form.data.rating > 0);
    let armor: Vec<_> = forms.armor.iter().filter(can_wear).collect();
    let mut own = Both::new(game);
    let mut covered = 0;
    let biped = zeros(0x10 + 44 * 0x58);
    for _ in 0..random.below(6) {
        let form = armor[random.below(armor.len() as u32) as usize];
        let parts = form.data.body_parts;
        if covered & parts != 0 {
            continue;
        }
        covered |= parts;
        let particulars = some_particulars(form.id, random, forms);
        own.add(form.id, Stack { count: 1, marks: Marks::from_bits_retain(1), particulars }, loaded, game);
        for part in (0..32).filter(|part| parts & 1 << part != 0) {
            write(biped, 0x10 + part * 0x58, loaded.address(form.id));
        }
    }
    BODY.store(biped, Relaxed);
    write(read(player, 0), GET_BODY, body as *const c_void);
    write(own.theirs, 0x74, PLAYER);
    write(player, 0xf8, own.theirs);

    let bows: Vec<_> =
        forms.weapons.iter().filter(|form| form.data.stats.kind == Some(WeaponKind::Bow)).map(|form| form.id).collect();
    let others: Vec<_> = forms.weapons.iter().map(|form| form.id).take(50).collect();
    let weapon = match random.below(3) {
        0 => None,
        1 if !bows.is_empty() => Some(bows[random.below(bows.len() as u32) as usize]),
        _ => Some(others[random.below(others.len() as u32) as usize]),
    };
    HELD.store(weapon.map_or(0, |id| loaded.address(id)), Relaxed);
    let holds_bow = weapon.is_some_and(|id| bows.contains(&id));
    let ammo = Gain { strength: random.below(40) as f32, price: random.below(20) as i32 };
    // SAFETY: two numbers of the game.
    unsafe {
        *game.global::<f32>(AMMO[0]) = ammo.strength;
        *game.global::<i32>(AMMO[1]) = ammo.price;
    }
    let nobody = f4_gameplay::inventory::Inventory::default();
    let judge = Player { forms, own: &nobody };
    let armor = own.things(forms).iter().filter_map(|thing| Piece::of(thing, &judge, forms)).collect();
    Equipped { holds_bow, ammo, armor }
}

/// The things of the container, for the port.
struct Real<'a> {
    both: &'a Both,
    things: &'a [Thing<'a>],
    forms: &'a Forms,
    known: &'a KnownForms,
    sought: &'a Sought,
    equipped: &'a Equipped,
    is_in_jail: bool,
    is_actor: bool,
    has_dropped: bool,
    core: Option<(FormId, u16)>,
    /// Whether parts of armor count for its place, as they do outside of this test.
    counts_parts: bool,
}

impl Inventory for Real<'_> {
    fn add_dropped(&mut self, _: ReferenceKey) -> bool {
        self.has_dropped
    }

    fn remove_dropped(&mut self, _: ReferenceKey) {}

    fn list(&mut self, _: ReferenceKey, list: &mut List) {
        let forms = self.forms;
        let nobody = f4_gameplay::inventory::Inventory::default();
        let player = Player { forms, own: &nobody };
        let sorting = Sorting { player: Player { forms, own: &nobody }, things: self.things };
        let judge: &dyn Judge = if self.counts_parts { &player } else { &sorting };
        let looks_same = |one: &Thing<'_>, other: &Thing<'_>| {
            let held = self.both.ours.held();
            let stacks = held.iter().find(|held| held.object() == one.object.id()).unwrap().stacks();
            let [one, other] = [one, other].map(|thing| &stacks[usize::from(thing.stack)].particulars);
            one.looks_like(other, forms)
        };
        let shelf = Shelf {
            judge,
            forms,
            known: self.known,
            sought: self.sought,
            equipped: self.equipped,
            ammo_damage: &|ammo: &Form<Ammo>| damage_of_ammo(ammo.id),
            is_in_jail: self.is_in_jail,
            looks_same: &looks_same,
        };
        shelf.fill(list, self.things, SORTS_BELOW);
    }

    fn show(&self, _: ReferenceKey, entry: &Entry) -> Option<Shown> {
        let nobody = f4_gameplay::inventory::Inventory::default();
        let viewer = Viewer {
            judge: &Player { forms: self.forms, own: &nobody },
            forms: self.forms,
            known: self.known,
            own: &[],
            one_cap: "Bottle Cap",
            is_tagged: &is_wanted,
        };
        viewer.show(entry, self.things)
    }

    fn has_any(&self, _: ReferenceKey) -> bool {
        true
    }

    fn count(&self, _: ReferenceKey, entry: &Entry) -> u32 {
        entry.count(self.things)
    }

    fn lying(&self, _: ReferenceKey, _: &Entry) -> Option<FormId> {
        let lying = LYING.load(Relaxed);
        (lying != 0).then(|| moves::id_of(lying))
    }

    fn steal_value(&self, _: ReferenceKey, entry: &Entry, count: u32) -> u32 {
        moves::value_of(entry.stacks[0], count, self.is_actor)
    }

    fn best_core(&self) -> Option<(FormId, u16)> {
        self.core
    }

    fn has_core(&self, _: ReferenceKey) -> bool {
        false
    }
}

fn entries_here(list: &List) -> Vec<(FormId, Vec<u16>)> {
    list.entries().iter().map(|entry| (entry.object, entry.stacks.clone())).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_small_list_does_the_same() {
    with_references(|loaded, game, player, container| {
        let forms = &loaded.forms;
        let known = KnownForms::find(forms);
        let sought = sought(loaded, game);
        // `InitSDM` of what has all sources of events, as scrolling tells others.
        call!(game, 0x1_41b1_b4f0, fn());
        let random = &mut Random::new(31);
        let mut keys = SlotMap::<ReferenceKey, ()>::with_key();
        let key = keys.insert(());
        let (mut moved_armor, mut entries, mut by_name, mut taken, mut picked_up, mut stolen) = (0, 0, 0, 0, 0, 0);
        for round in 0..rounds(1000) {
            let equipped = equip(player, random, loaded, game);
            let is_in_jail = random.below(4) == 0;
            write(player, 0xa30, u32::from(is_in_jail));
            let is_actor = random.below(3) == 0;
            write(container, 0x1a, if is_actor { 0x41_u8 } else { 0x40 });
            IS_DEAD.store(true, Relaxed);
            let mut both = Both::new(game);
            let count = random.below(20);
            // Half of the dead wear things, and now and then there are only arms and clothes.
            let wears = is_actor && random.below(2) == 0;
            if random.below(3) == 0 {
                fill_with_arms(&mut both, count, wears, random, loaded, game);
            } else {
                fill(&mut both, count, wears, random, loaded, game);
            }
            write(both.theirs, 0x74, CONTAINER);
            write(container, 0xf8, both.theirs);

            // `UpdateInventoryInterface`
            let model = make_model();
            call!(game, 0x1_40a9_1e20, fn(Address, &u32, bool), model, &CONTAINER, false);
            let things = both.things(forms);
            let is_picked_up = random.below(4) == 0;
            // A reference only counts if somebody dropped it here.
            let is_known = is_picked_up || random.below(4) == 0;
            LYING.store(if is_known { lying() } else { 0 }, Relaxed);
            let mut real = Real {
                both: &both,
                things: &things,
                forms,
                known: &known,
                sought: &sought,
                equipped: &equipped,
                is_in_jail,
                is_actor,
                has_dropped: is_picked_up,
                core: None,
                counts_parts: false,
            };
            let mut list = List::default();
            real.list(key, &mut list);
            let there = entries_there(model + place::INTERFACE, &both, game);
            assert_eq!(entries_here(&list), there, "{round}");
            entries += there.len();
            // With its parts, armor is in another place now and then. Nothing else is.
            real.counts_parts = true;
            real.list(key, &mut list);
            real.counts_parts = false;
            let without_armor = |list: Vec<(FormId, Vec<u16>)>| {
                list.into_iter().filter(|(object, _)| forms.armor.get(*object).is_none()).collect::<Vec<_>>()
            };
            moved_armor += usize::from(entries_here(&list) != there);
            assert_eq!(without_armor(entries_here(&list)), without_armor(there), "{round}");
            by_name += usize::from(things.chunk_by(|one, next| one.object.id() == next.object.id()).count() >= 15);

            // The same in the keeper, with a place in the list.
            let is_theft = !is_actor && random.below(2) == 0;
            let mut keeper = Keeper::default();
            keeper.set_fitting(true);
            let picked = Picked {
                container: key,
                inventory: key,
                name: "Box".into(),
                kind: if is_theft { Kind::Theft } else { Kind::Loot },
                candidate: Candidate { has_container: true, what: What::Other, ..Candidate::default() },
                is_locked: false,
                is_inventory_locked: false,
                is_actor,
                is_useless_in_fight: false,
                has_ingredients: false,
            };
            let now = Now { may_press: true, may_use: true, ..Now::default() };
            keeper.look(Some(&picked), &now, &mut real);
            let press = |keeper: &mut Keeper, real: &mut Real<'_>, action: &str, value: f32, held: f32| {
                let press = Press { device: Device::Keyboard, button: Button(0), value, held };
                keeper.press(Name::new(action), &press, &now, 0.05, real).deeds
            };
            show(model, game);
            let downs = random.below(13);
            for step in 0..downs + random.below(9) {
                if step < downs {
                    press(&mut keeper, &mut real, "QuickContainerDown", 0.0, 0.1);
                    call!(game, 0x1_40a9_30b0, fn(Address), model);
                } else {
                    press(&mut keeper, &mut real, "QuickContainerUp", 0.0, 0.1);
                    call!(game, 0x1_40a9_3040, fn(Address), model);
                }
                keeper.look(Some(&picked), &now, &mut real);
                show(model, game);
            }
            let lines = show(model, game);
            let contents = keeper.contents.get().unwrap();
            let ours: Vec<_> = contents.lines.iter().map(numbers_of).collect();
            assert_eq!(ours, lines, "{round}");
            let [first, chosen] = [place::FIRST, place::CHOSEN].map(|place| read::<i32>(model, place));
            assert_eq!(contents.chosen.map(|line| line as i32), (!lines.is_empty()).then_some(chosen - first));

            // The player takes the thing, unless they have used the container already.
            let was_used = random.below(3) == 0;
            write(model, place::KIND, Kind::ALL.iter().position(|kind| *kind == picked.kind).unwrap() as u32);
            write(model, place::HAS_DROPPED, is_picked_up);
            write(model, place::IS_USED, false);
            write(model, place::WAS_USED, was_used);
            locked(&DEEDS).clear();
            locked(&OTHERS).clear();
            // `TakeSelectedItem`
            call!(game, 0x1_40a9_2810, fn(Address), model);
            let theirs = (std::mem::take(&mut *locked(&DEEDS)), std::mem::take(&mut *locked(&OTHERS)));
            press(&mut keeper, &mut real, "QCTakeItem", 1.0, 0.0);
            let mut deeds = press(&mut keeper, &mut real, "QCTakeItem", 0.0, 0.1);
            if was_used {
                deeds.retain(|deed| !matches!(deed, Deed::Use(_)));
            }
            let ours = split(deeds);
            assert_eq!(ours, theirs, "{round}");
            taken += usize::from(!ours.0.is_empty());
            picked_up += usize::from(matches!(ours.0.first(), Some(container::Deed::PickUp { .. })));
            stolen += usize::from(matches!(ours.0.first(), Some(container::Deed::Acquire(_, Acquired::Stolen))));
        }
        println!("{entries} entries, {by_name} lists by name, {taken} taken, {picked_up} picked up, {stolen} stolen");
        println!("{moved_armor} lists with armor in another place because of its parts");
        assert!(moved_armor > 0 && entries > 2000 && by_name > 30 && taken > 200 && picked_up > 30 && stolen > 50);
    });
}

/// Something that lies in the world.
fn lying() -> Address {
    let reference = zeros(0x200);
    write(reference, 0x14, 0xff00_1234_u32);
    reference
}

/// Deeds as the stand-ins write them down.
fn split(deeds: Vec<Deed>) -> (Vec<container::Deed>, Vec<(usize, String)>) {
    let (mut of_menu, mut others) = (Vec::new(), Vec::new());
    for deed in deeds {
        let other = match deed {
            Deed::Exchange(deed) => {
                of_menu.push(deed);
                continue;
            }
            Deed::Use(_) => "used".to_owned(),
            Deed::Alarm { value, .. } => format!("alarm {value}"),
            Deed::Close(_) => "closed".to_owned(),
            other => panic!("not for taking: {other:?}"),
        };
        others.push((of_menu.len(), other));
    }
    (of_menu, others)
}

/// A line without whether it is better, as the port is asked about a player who wears nothing for that.
type Numbers = (String, [u32; 3], [bool; 3]);

fn numbers_of(shown: &Shown) -> Numbers {
    let numbers = [shown.count, shown.wearing as u32, shown.pages.bits()];
    (shown.name.clone(), numbers, [shown.is_legendary, shown.is_favorite, shown.is_tagged])
}

/// Lets the game fill its lines, by `PopulateItemList`, and reads them.
fn show(model: Address, game: &Game) -> Vec<Numbers> {
    const INLINE: u32 = 1 << 31;
    const COUNT: usize = 0x80;
    let lines = zeros(0x100);
    write(lines, 0, INLINE);
    call!(game, 0x1_40a9_2050, fn(Address, Address), model, lines);
    let items = if read::<u32>(lines, 0) & INLINE != 0 { lines + 8 } else { read(lines, 8) };
    let line = |place: usize| {
        let item = items + place * 0x18;
        (text_of(read(item, 0), game), read(item, 8), read(item, 0x14))
    };
    (0..read::<u32>(lines, COUNT) as usize).map(line).collect()
}

/// The text of a `BSFixedStringCS`.
fn text_of(name: usize, game: &Game) -> String {
    let text = call!(game, 0x1_41b4_1fe0, fn(&usize) -> *const u8, &name);
    // SAFETY: the game ends its texts with a zero.
    unsafe { f4_oracle::game::text(text) }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_best_core_goes_into_the_frame() {
    with_references(|loaded, game, player, container| {
        /// `fNewBatteryCapacity`, as the game has it.
        const FULL: usize = 0x1_4372_a848;
        // SAFETY: a number of the game.
        let full = unsafe { *game.global::<f32>(FULL) };
        let forms = &loaded.forms;
        let known = KnownForms::find(forms);
        let cores: Vec<_> = forms.ammo.iter().filter(|form| is_core(form, &known)).map(|form| form.id).collect();
        assert!(!cores.is_empty());
        let random = &mut Random::new(41);
        let mut found = 0;
        for round in 0..rounds(400) {
            let mut own = Both::new(game);
            let some = random.below(4);
            fill(&mut own, some, false, random, loaded, game);
            for _ in 0..random.below(5) {
                let core = cores[random.below(cores.len() as u32) as usize];
                let mut particulars = f4_gameplay::inventory::Particulars::default();
                // A share of what was in it at first. Without one, it was never used.
                if let Some(health) = [None, Some(0.9), Some(0.5), Some(0.25), Some(0.0)][random.below(5) as usize] {
                    particulars.item.set_health(health);
                }
                own.add(core, Stack { count: 1, marks: Marks::empty(), particulars }, loaded, game);
            }
            write(own.theirs, 0x74, PLAYER);
            write(player, 0xf8, own.theirs);
            locked(&DEEDS).clear();
            locked(&OTHERS).clear();
            // `TransferBestPowerArmorBattery`
            call!(game, 0x1_40a9_2d60, fn(Address, Address), make_model(), container);
            let moved = locked(&DEEDS).iter().find_map(|deed| match deed {
                container::Deed::Move(moved) => Some((moved.from, moved.object, moved.stacks.clone(), moved.count)),
                _ => None,
            });
            let things = own.things(forms);
            let ours = best_core(&things, &known, full);
            let ours = ours.map(|core| (Side::Player, core.object.id(), vec![core.stack], 1));
            assert_eq!(ours, moved, "{round}");
            assert_eq!(locked(&OTHERS).last().map(|(_, deed)| deed.as_str()), ours.as_ref().map(|_| "locked"));
            found += usize::from(ours.is_some());
        }
        assert!(found > 100, "{found}");
    });
}

fn is_core(form: &Form<Ammo>, known: &KnownForms) -> bool {
    known.is_battery(f4_ui::items::Object::Ammo(form))
}
