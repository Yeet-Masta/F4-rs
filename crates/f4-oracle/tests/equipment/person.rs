//! Somebody whom both dress: an actor of the game with the objects that the functions here read, and the same for the
//! port.

use std::{
    ffi::CString,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use f4_core::random::Random;
use f4_forms::{
    Form, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::EquipSlot,
    equipment::Weapon,
    instance::{Assembly, Attached, Buildable},
    magic::Enchantment,
    part::Part,
    race::Race,
};
use f4_gameplay::{
    equipment::{
        Body, Deed, Dressing, Gear, InUse, Place, Shown, SlotKinds, SpecialForms, Waiting, Wearer, choosing::Judge,
    },
    inventory::{
        Inventory, Marks, Particulars, Stack,
        moving::{Event, Exchange, Holder, HolderKind, PLAYER, Supply},
        stack::UniqueNumber,
        worth::Carried,
    },
};
use f4_oracle::game::{Game, game};

use super::{
    Address, call,
    loaded::{Loaded, all_forms, form_of_number},
    locked, read,
    stand_ins::{self, AMMO, IN_USE, ITEM_SIZE, MIDDLE_HIGH, MODEL, PART_SIZE, THING, TRUTH, Truth, id_of},
    write, zeros,
};

/// Where an actor of the game has what is used here.
const BASE: usize = 0xe0;
const HAS_MODEL: usize = 0xf0;
pub const INVENTORY: usize = 0xf8;
const EXTRA: usize = 0x100;
const STATE: usize = 0x134;
pub const PROCESS: usize = 0x300;
pub const RACE: usize = 0x418;
/// Where the player has what they held in single hands.
const ONE_HANDED: usize = 0xc98;
/// Where somebody near has what waits.
const WAITING: usize = 0x220;

/// Where the game has the player, both times, and other objects that there is one of.
const THE_PLAYER: [usize; 2] = [0x1_459d_6fd0, 0x1_45aa_4388];
pub const MANAGER: usize = 0x1_459d_75c8;
const INTERFACE: usize = 0x1_458d_4980;
const ALL_FORMS: usize = 0x1_458c_f080;
const MENUS: usize = 0x1_458d_0898;
const SAVES: usize = 0x1_45a7_3360;
/// The setting `bDisableGearedUp:General`.
const WEARS_NO_WEAPONS: usize = 0x1_4371_54d8;

/// The number by which the game finds them.
const HANDLE: u32 = 5;
pub const LYING_HANDLE: u32 = 6;

/// How many there are, the marks, how many parts, how whole, and the number for scripts.
type StackState = (u32, u16, usize, Option<u32>, u16);

/// What somebody has, as one can compare it.
#[derive(Debug, PartialEq)]
pub struct State {
    /// Each kind with its stacks: how many, marks, number of parts, and health and poison as far as there are any.
    pub listed: Vec<(FormId, Vec<StackState>)>,
    pub in_use: Vec<(FormId, FormId, u32, Option<FormId>)>,
    pub one_handed: Vec<(FormId, FormId)>,
    /// Whether it is to be put on, what, which stack, how many, and where.
    pub waiting: Vec<(bool, FormId, u32, u32, Option<FormId>)>,
    pub shown: Vec<Option<FormId>>,
}

impl State {
    /// Fails if both are not the same, and then only shows what differs.
    #[track_caller]
    pub fn assert_same(&self, theirs: &Self, at: &str) {
        for (ours, theirs) in self.listed.iter().zip(&theirs.listed) {
            assert_eq!(ours, theirs, "{at}");
        }
        let only = |some: &[(FormId, _)], count: usize| some.iter().skip(count).map(|(id, _)| *id).collect::<Vec<_>>();
        let (count, other) = (self.listed.len(), theirs.listed.len());
        assert_eq!(only(&self.listed, other), only(&theirs.listed, count), "{at}");
        assert_eq!(self.in_use, theirs.in_use, "{at}");
        assert_eq!(self.one_handed, theirs.one_handed, "{at}");
        assert_eq!(self.waiting, theirs.waiting, "{at}");
        assert_eq!(self.shown, theirs.shown, "{at}");
        assert_eq!(self, theirs, "{at}");
    }
}

/// Somebody, for both.
pub struct Person<'a> {
    pub loaded: &'static Loaded,
    pub game: &'a Game,
    pub actor: Address,
    body: Address,
    pub base: Address,
    pub holder: Holder,
    pub race: &'static Form<Race>,
    pub gear: Gear,
    pub inventory: Inventory,
    pub shown: Shown,
    pub skin: Option<FormId>,
    pub truth: Truth,
    pub can_wait: bool,
    pub has_weapon_out: bool,
    pub shown_weapons: u8,
    pub wears_weapons: bool,
    pub special: SpecialForms,
    optional: Vec<Link<EquipSlot>>,
    for_items: Vec<Link<EquipSlot>>,
    pub deeds: Vec<Deed>,
    pub events: Vec<Event>,
    /// What the port ate.
    pub eaten: Vec<(FormId, u32)>,
}

/// Answers the port as the stand-ins answer the game.
pub struct Answers<'a> {
    seed: u32,
    eaten: &'a mut Vec<(FormId, u32)>,
}

impl Body for Answers<'_> {
    fn is_crippled(&self, value: Link<ActorValue>) -> bool {
        stand_ins::is_crippled(value.id, self.seed)
    }

    fn is_attacking(&self, place: Place) -> bool {
        stand_ins::is_attacking(place.0, self.seed)
    }

    fn is_starting_attack(&self, place: Place) -> bool {
        stand_ins::is_starting(place.0, self.seed)
    }

    fn rounds(&self, place: Place) -> u32 {
        stand_ins::rounds_at(place.0, self.seed)
    }

    fn can_wear_magic(&self, enchantment: Link<Enchantment>) -> bool {
        stand_ins::can_wear_magic(enchantment.id, self.seed)
    }

    fn uses_with_animation(&mut self, _: FormId) -> bool {
        false
    }

    fn consumes(&mut self, object: FormId, stack: usize) -> bool {
        self.eaten.push((object, stack.try_into().unwrap()));
        stand_ins::goes_down(object)
    }
}

/// Judges weapons by numbers that the game gets too.
pub struct ByNumber(pub u32);

impl Judge for ByNumber {
    fn damage_per_second(&self, weapon: FormId, parts: Option<&Assembly>) -> f32 {
        stand_ins::damage_per_second(weapon, parts.is_some())
    }

    fn has_animations(&self, _: FormId, _: Option<&Assembly>) -> bool {
        stand_ins::has_animations(self.0)
    }
}

/// Nothing comes from lists here, and nothing gets parts by chance.
struct NoChance;

impl Supply for NoChance {
    fn assemble(&mut self, _: FormId, _: Option<&f4_forms::draw::Conditions>) -> Option<Assembly> {
        None
    }

    fn draw(&mut self, _: FormId, _: u16, _: u16) -> Vec<f4_forms::draw::Taken<'_>> {
        Vec::new()
    }
}

extern "win64" fn nothing() -> usize {
    0
}

/// The race and everything else that a test needs, with a game that is ready for it.
pub fn with_game(action: impl FnOnce(&'static Loaded, &Game)) {
    // `ActorUtils::CalculateDamageTypeResistances`.
    with_all_of_game(|loaded, game| {
        // SAFETY: the signature is that of the original, which a test of its own needs.
        unsafe {
            game.with_replaced(0x1_40ca_6040, stand_ins::change_resistances as *const _, |game| action(loaded, game));
        }
    });
}

/// As [`with_game`], but the game also works out what armor stops.
pub fn with_all_of_game(action: impl FnOnce(&'static Loaded, &mut Game)) {
    const HAS_NO_NUMBER: usize = 0x6fa;
    /// Where a default object has its form.
    const FORM: usize = 0x20;
    let mut game = game();
    let loaded = Loaded::of(&mut game);
    stand_ins::replace(&mut game);
    let special = SpecialForms::find(&loaded.forms);
    let [junk_jet, syringer] = special.stand_ins;
    let label = special.power_armor.unwrap();
    let pieces = loaded.forms.armor.iter().filter(|armor| armor.data.equipment.keywords.0.contains(&label));
    *locked(&stand_ins::PIECES) = pieces.map(|armor| armor.id).collect();
    let objects = [
        (0x1_458d_e970, special.power_armor.map(|form| form.id)),
        (0x1_458d_e8c8, special.battery.map(|form| form.id)),
        (0x1_458d_e938, special.own_light.map(|form| form.id)),
        (0x1_458e_3238, junk_jet.map(|form| form.id)),
        (0x1_458e_32a8, syringer.map(|form| form.id)),
        (0x1_459d_c5e0, special.not_for_player.map(|form| form.id)),
        (0x1_459d_cb90, special.stimpak.map(|form| form.id)),
        (0x1_459d_cdc0, special.repair_kit.map(|form| form.id)),
    ];
    let has_no_number = game.thread_local::<bool>(HAS_NO_NUMBER);
    let interface = call!(game, 0x1_40d4_5280, fn(Address) -> Address, zeros(0xd0));
    // SAFETY: the game has pointers and a byte of this thread there, and the objects have what the functions here read.
    unsafe {
        for (object, form) in objects {
            let form = form.unwrap_or_else(|| panic!("the owner's plugins have no default object for {object:#x}"));
            *game.global::<Address>(object + FORM) = loaded.address(form);
        }
        *has_no_number = true;
        *game.global::<Address>(ALL_FORMS) = all_forms();
        *game.global::<Address>(MANAGER) = zeros(0x200);
        *game.global::<Address>(MENUS) = zeros(0x400);
        *game.global::<Address>(SAVES) = zeros(0x1000);
        *game.global::<Address>(INTERFACE) = interface;
    }
    action(loaded, &mut game);
    // SAFETY: as above.
    unsafe {
        *has_no_number = false;
        *game.global::<bool>(WEARS_NO_WEAPONS) = true;
        for global in [ALL_FORMS, MANAGER, MENUS, SAVES, INTERFACE].into_iter().chain(THE_PLAYER) {
            *game.global::<Address>(global) = 0;
        }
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

fn pick<T: Copy>(from: &[T], random: &mut Random) -> T {
    from[random.below(from.len() as u32) as usize]
}

fn chance(random: &mut Random, one_in: u32) -> bool {
    random.below(one_in) == 0
}

/// Somebody in the game whose functions are those of the game that are compared, and else stand-ins.
fn new_actor(id: FormId) -> Address {
    /// The functions of `Actor` and `PlayerCharacter` that are compared.
    const ADD_WORN: usize = 0x378;
    const REMOVE_ALL_WORN: usize = 0x3a8;
    const SET_FIXED: usize = 0x390;
    const WEAR_OUTFIT: usize = 0x370;
    const REMOVE: usize = 0x368;
    const DROP: usize = 0x758;
    const GET_BODY: [usize; 2] = [0x508, 0x510];

    let is_player = id == PLAYER;
    let table = vec![nothing as *const () as usize; 0x200].leak();
    for (place, function) in stand_ins::OWN {
        table[place / 8] = function as usize;
    }
    table[ADD_WORN / 8] = if is_player { 0x1_40eb_8e80 } else { 0x1_40dc_0530 };
    table[REMOVE_ALL_WORN / 8] = 0x1_40d8_e5c0;
    table[SET_FIXED / 8] = 0x1_40da_45c0;
    table[WEAR_OUTFIT / 8] = 0x1_40dc_0310;
    table[REMOVE / 8] = 0x1_40da_dd90;
    table[DROP / 8] = if is_player { 0x1_40e9_eca0 } else { 0x1_40d8_ee10 };
    for place in GET_BODY {
        table[place / 8] = body_of as *const () as usize;
    }
    let values = vec![nothing as *const () as usize; 16].leak();
    values[0x30 / 8] = stand_ins::change_value as *const () as usize;
    values[1] = no_value as *const () as usize;
    values[0x20 / 8] = stand_ins::set_base as *const () as usize;
    values[0x28 / 8] = stand_ins::add_to_base as *const () as usize;
    values[0x48 / 8] = stand_ins::set_base as *const () as usize;

    let actor = zeros(0x1000);
    write(actor, 0, table.as_ptr());
    write(actor, 0x14, id.0);
    write(actor, 0x1a, 0x41_u8);
    write(actor, 0x20, table.as_ptr());
    write(actor, 0x58, values.as_ptr());
    actor
}

/// Tells the game who the player is, with their person. If it is not the one that is compared, it is somebody else.
fn set_player(player: Option<(Address, Address)>, game: &Game) {
    let (actor, person) = player.unwrap_or_else(|| (zeros(0x1000), zeros(0x800)));
    // The functions of the person are not asked for anything.
    write(person, 0, vec![nothing as *const () as usize; 0x200].leak().as_ptr());
    write(person, 0x14, 7_u32);
    write(actor, BASE, person);
    for global in THE_PLAYER {
        // SAFETY: the game has a pointer there.
        unsafe { *game.global::<Address>(global) = actor };
    }
}

/// Makes a place around somebody, and a reference that lies there.
fn put_something_down(actor: Address, game: &Game) {
    let none = vec![nothing as *const () as usize; 0x200].leak();
    let lying = zeros(0x1000);
    write(lying, 0, none.as_ptr());
    write(lying, 0x20, none.as_ptr());
    give_handle(lying, LYING_HANDLE, game);
    *locked(&stand_ins::LYING) = lying;
    write(actor, 0xb8, zeros(0x200));
    // What says whether somebody can be hurt.
    write(actor, 0x110, none.as_ptr());
}

/// The slots that have a flag.
fn slots_with(flag: u32, loaded: &Loaded) -> Vec<Link<EquipSlot>> {
    let has = |slot: &&Form<EquipSlot>| read::<u32>(loaded.address(slot.id), 0x38) & flag != 0;
    loaded.forms.equip_slots.iter().filter(has).map(|slot| Link::new(slot.id)).collect()
}

impl<'a> Person<'a> {
    pub fn new(loaded: &'static Loaded, game: &'a Game, random: &mut Random) -> Self {
        let forms = &loaded.forms;
        let is_player = chance(random, 2);
        let races: Vec<_> = forms.races.iter().filter(|race| race.data.equip_slots(forms).len() > 1).collect();
        let human = races.iter().find(|race| race.id == FormId(0x1_3746)).unwrap();
        let race: &'static Form<Race> = if chance(random, 4) { pick(&races, random) } else { human };
        let id = if is_player { PLAYER } else { FormId(0x900) };

        let actor = new_actor(id);
        let base = zeros(0x800);
        write(base, 0x1a, 0x2d_u8);
        write(base, 0x1b8, loaded.address(race.id));
        let skin = forms.armor.iter().nth(random.below(40) as usize).unwrap().id;
        write(base, 0x200, loaded.address(skin));
        write(actor, BASE, base);
        write(actor, HAS_MODEL, zeros(0x200));
        give_handle(actor, HANDLE, game);
        put_something_down(actor, game);
        let owner = HANDLE;
        let list = call!(game, 0x1_401a_b0e0, fn(Address, Address, &u32) -> Address, zeros(0x80), 0, &owner);
        write(actor, INVENTORY, list);
        write(actor, EXTRA, call!(game, 0x1_4008_0750, fn(Address) -> Address, zeros(0x28)));
        let process = zeros(0x200);
        let is_near = !chance(random, 8);
        if is_near {
            write(process, MIDDLE_HIGH, zeros(0xa00));
        }
        write(actor, PROCESS, process);
        write(actor, RACE, loaded.address(race.id));
        let can_wait = chance(random, 3);
        // How closely somebody is looked at: what is behind 1 cannot wait.
        write(process, 0xdf, if can_wait { 0_u8 } else { 2 });
        let has_weapon_out = chance(random, 2);
        const IS_OUT: u32 = 3 << 1;
        write(actor, STATE, if has_weapon_out { IS_OUT } else { 0 });
        let body = zeros(0x10 + 0x2c * PART_SIZE + 0x200);
        write(body, 0, 0x10_0000_u32);
        write(actor, BODY, zeros(0x10));
        write(read::<Address>(actor, BODY), 0, body);
        set_player(is_player.then_some((actor, base)), game);
        let (shown_weapons, wears_weapons) = (random.below(4) as u8, chance(random, 3));
        write(base, 0x23e, shown_weapons);
        // SAFETY: the game has the value of a setting there.
        unsafe { *game.global::<bool>(WEARS_NO_WEAPONS) = !wears_weapons };
        let weapons = random.below(4) as u8;
        for place in 0..weapons {
            write(body, usize::from(place) * PART_SIZE + 0xb40, 1_usize);
        }
        let with = |flag| slots_with(flag, loaded);
        let truth = Truth {
            seed: random.number(),
            is_dead: chance(random, 10),
            is_in_power_armor: chance(random, 5),
            fights_from_furniture: chance(random, 6),
            shines: chance(random, 2),
            is_fighting: chance(random, 3),
            is_on_property: chance(random, 2),
        };
        *locked(&TRUTH) = truth;
        let kind = if truth.is_dead { HolderKind::Dead } else { HolderKind::Living };
        locked(&stand_ins::EATEN).clear();
        stand_ins::take_deeds();
        Self {
            loaded,
            game,
            actor,
            body,
            holder: Holder { id, base: FormId(0x901), kind, owner: None, level: 10 },
            race,
            gear: Gear { in_use: is_near.then(Vec::new), ..Gear::default() },
            inventory: Inventory::default(),
            shown: Shown { armor: [None; 32], weapons },
            skin: Some(skin),
            truth,
            can_wait,
            has_weapon_out,
            shown_weapons,
            wears_weapons,
            base,
            special: SpecialForms::find(forms),
            optional: with(1 << 1),
            for_items: with(1 << 2),
            deeds: Vec::new(),
            events: Vec::new(),
            eaten: Vec::new(),
        }
    }

    pub fn is_player(&self) -> bool {
        self.holder.id == PLAYER
    }

    pub fn forms(&self) -> &'static Forms {
        &self.loaded.forms
    }

    /// Lets the port do something.
    pub fn here<R>(&mut self, action: impl FnOnce(&mut Dressing<'_, '_, Answers<'_>>) -> R) -> R {
        let forms = self.forms();
        let mut exchange = Exchange { forms, supply: &mut NoChance, events: &mut self.events };
        let mut body = Answers { seed: self.truth.seed, eaten: &mut self.eaten };
        let wearer = Wearer {
            holder: &self.holder,
            race: &self.race.data,
            skin: self.skin,
            shown_weapons: self.shown_weapons,
            can_wait: self.can_wait,
            is_in_power_armor: self.truth.is_in_power_armor,
            fights_from_furniture: self.truth.fights_from_furniture,
            has_weapon_out: self.has_weapon_out,
            is_fighting: self.truth.is_fighting,
            shines: self.truth.shines,
            wears_weapons: self.wears_weapons,
            takes_stimpaks: false,
            is_robot: false,
        };
        action(&mut Dressing {
            gear: &mut self.gear,
            inventory: &mut self.inventory,
            wearer,
            body: &mut body,
            shown: Some(&mut self.shown),
            exchange: &mut exchange,
            special: &self.special,
            slots: SlotKinds { for_items: &self.for_items, optional: &self.optional },
            replacing: None,
            deeds: &mut self.deeds,
        })
    }

    /// Gives both the same.
    pub fn add(&mut self, object: FormId, stack: Stack) {
        let form = self.loaded.address(object);
        let extra = make_particulars(self.game, &stack.particulars, form);
        let (count, marks) = (stack.count, stack.marks.bits());
        call!(
            self.game,
            0x1_401a_b460,
            fn(Address, Address, u32, Address, u16),
            self.list(),
            form,
            count,
            extra,
            marks
        );
        self.inventory.add(object, stack, self.forms());
    }

    pub fn list(&self) -> Address {
        read(self.actor, INVENTORY)
    }

    /// What somebody uses in the game.
    pub fn in_use_there(&self) -> impl Iterator<Item = Address> {
        let near: Address = read(read(self.actor, PROCESS), MIDDLE_HIGH);
        let (start, count): (Address, u32) =
            if near == 0 { (0, 0) } else { (read(near, IN_USE), read(near, IN_USE + 0x10)) };
        (0..count as usize).map(move |place| start + place * ITEM_SIZE)
    }

    /// The thing of a kind in the list of the game.
    pub fn item(&self, object: FormId) -> Option<Address> {
        items(self.list()).find(|item| id_of(read(*item, 0)) == object)
    }

    /// Lets one see now what is worn, on both sides.
    pub fn show_worn(&mut self) {
        let mut armor = [None; 32];
        // One sees the skin where nothing else is.
        let skin = self.skin.and_then(|skin| self.forms().armor.get(skin)).unwrap();
        for part in (0..32).filter(|part| skin.data.body_parts & 1 << part != 0) {
            armor[part] = Some(skin.id);
        }
        for held in self.inventory.held().iter().filter(|held| held.stacks()[0].is_worn()) {
            let Some(form) = self.forms().armor.get(held.object()) else { continue };
            for part in (0..32).filter(|part| form.data.body_parts & 1 << part != 0) {
                armor[part] = Some(form.id);
            }
        }
        self.shown.armor = armor;
        for (place, armor) in armor.iter().enumerate() {
            let form = armor.map_or(0, |armor| self.loaded.address(armor));
            write(self.body, place * PART_SIZE + THING, form);
            write(self.body, place * PART_SIZE + MODEL, form);
        }
    }

    pub fn state_here(&self) -> State {
        let parts = |assembly: Option<&Assembly>| assembly.map_or(0, |assembly| assembly.parts.len());
        let listed = self.inventory.held().iter().map(|held| {
            let stacks = held.stacks().iter().map(|stack| {
                let own = &stack.particulars;
                let unique = own.unique.map_or(0, |unique| unique.number);
                (
                    stack.count,
                    stack.marks.bits(),
                    parts(own.assembly.as_ref()),
                    own.item.health().map(f32::to_bits),
                    unique,
                )
            });
            (held.object(), stacks.collect())
        });
        let short = |item: &InUse| (item.object, item.slot.id);
        let waiting = self.gear.waiting.iter().map(|waiting| {
            let slot = |slot: Option<Link<EquipSlot>>| slot.map(|slot| slot.id);
            match waiting {
                Waiting::On(on) => (true, on.object, on.stack as u32, on.count, slot(on.slot)),
                Waiting::Off(off) => {
                    let stack = off.stack.map_or(u32::MAX, |stack| stack as u32);
                    (false, off.object, stack, off.count, slot(off.slot))
                }
            }
        });
        let in_use = self.gear.in_use.iter().flatten();
        State {
            listed: listed.collect(),
            in_use: in_use.map(|item| (item.object, item.slot.id, item.place.0, item.ammo)).collect(),
            one_handed: self.gear.one_handed.iter().map(short).collect(),
            waiting: waiting.collect(),
            shown: self.shown.armor.to_vec(),
        }
    }

    pub fn state_there(&self) -> State {
        const PARTS: u8 = 0x35;
        const HEALTH: u8 = 0x25;
        const UNIQUE: u8 = 0x9f;
        let stacks = |item: Address| {
            let first: Address = read(item, 8);
            let stacks = std::iter::successors((first != 0).then_some(first), |stack| {
                Some(read::<Address>(*stack, 0x10)).filter(|next| *next != 0)
            });
            let stacks = stacks.map(|stack| {
                let extra: Address = read(stack, 0x18);
                let parts = stand_ins::extra_of(extra, PARTS).map_or(0, |parts| {
                    let values: Address = read(parts, 0x18);
                    let size =
                        if values == 0 { 0 } else { read::<u32>(read(values, 0), read::<u32>(values, 8) as usize) };
                    (size & 0xff_ffff) as usize / 8
                });
                let health = stand_ins::extra_of(extra, HEALTH).map(|health| read(health, 0x18));
                let unique = stand_ins::extra_of(extra, UNIQUE);
                let unique = unique.map_or(0, |unique| read::<u16>(unique, 0x18));
                (read(stack, 0x20), read(stack, 0x24), parts, health, unique)
            });
            stacks.collect::<Vec<_>>()
        };
        let array = |array: Address| {
            let (start, count): (Address, u32) = (read(array, 0), read(array, 0x10));
            (0..count as usize).map(move |place| start + place * ITEM_SIZE)
        };
        let known = |form: Address| (form != 0).then(|| id_of(form));
        let near: Address = read(read(self.actor, PROCESS), MIDDLE_HIGH);
        let in_use = (near != 0).then(|| array(near + IN_USE)).into_iter().flatten().map(|item| {
            let data: Address = read(item, 0x20);
            let ammo = if data == 0 { None } else { known(read(data, AMMO)) };
            (id_of(read(item, 0)), id_of(read(item, 0x10)), read(item, 0x18), ammo)
        });
        let first: Address = if near == 0 { 0 } else { read(near, WAITING) };
        let waiting = std::iter::successors((first != 0).then_some(first), |waiting| {
            Some(read::<Address>(*waiting, 0)).filter(|next| *next != 0)
        });
        let waiting = waiting.map(|waiting| {
            let slot = known(read(waiting, 0x18));
            (read::<u8>(waiting, 0x38) != 0, id_of(read(waiting, 8)), read(waiting, 0x10), read(waiting, 0x14), slot)
        });
        let one_handed = array(self.actor + ONE_HANDED).map(|item| (id_of(read(item, 0)), id_of(read(item, 0x10))));
        State {
            listed: items(self.list()).map(|item| (id_of(read(item, 0)), stacks(item))).collect(),
            in_use: in_use.collect(),
            one_handed: one_handed.collect(),
            waiting: waiting.collect(),
            shown: (0..32).map(|part| known(read(self.body, part * PART_SIZE + THING))).collect(),
        }
    }
}

/// Where the tests keep what one sees of an actor. The original has it in another object.
const BODY: usize = 0xff0;

/// `Actor::GetBiped`, which gives a pointer to a pointer.
extern "win64" fn body_of(who: Address) -> Address {
    read(who, BODY)
}

/// The function for an actor value, of which only that for armor matters here.
extern "win64" fn no_value(_: Address, _: Address) -> f32 {
    f32::from_bits(ARMOR_FACTOR.load(Relaxed))
}

/// The actor value `ArmorPerks`, as bits.
pub static ARMOR_FACTOR: AtomicU32 = AtomicU32::new(0);

pub fn items(list: Address) -> impl Iterator<Item = Address> {
    const SIZE: usize = 0x10;
    let (start, count): (Address, u32) = (read(list, 0x58), read(list, 0x68));
    (0..count as usize).map(move |place| start + place * SIZE)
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
    if let Some(key) = item.favorite_key {
        call!(game, 0x1_4008_a5e0, fn(Address, i8), list, key);
    }
    if let Some(outfit) = item.outfit {
        call!(game, 0x1_4008_8d60, fn(Address, Address), list, form_of_number(outfit.0));
    }
    if let Some(name) = &item.name
        && let f4_world::item::NameSource::Written(name) = &name.source
    {
        let name = CString::new(name.as_str()).unwrap();
        call!(game, 0x1_4008_9440, fn(Address, *const std::ffi::c_char), list, name.as_ptr());
    }
    if let Some(UniqueNumber { number, container }) = particulars.unique {
        call!(game, 0x1_4009_7c70, fn(Address, u16, u32), list, number, container.0);
    }
    if let Some(assembly) = &particulars.assembly {
        let extra = call!(game, 0x1_4004_2480, fn(Address) -> Address, zeros(0x28));
        for &Attached { part, index, rank, .. } in &assembly.parts {
            let part = form_of_number(part.id.0);
            call!(game, 0x1_4003_bf70, fn(Address, Address, u8, u8, bool), extra, part, index, rank, false);
        }
        call!(game, 0x1_4004_2fa0, fn(Address, Address) -> Address, list, extra);
        // `ExtraDataList::CreateInstanceData`.
        call!(game, 0x1_4008_a260, fn(Address, Address, bool) -> Address, list, form, false);
    }
    list
}

/// Some things that somebody can have, of which one can wear or use most.
pub fn some_things(random: &mut Random, forms: &Forms) -> Vec<(FormId, Stack)> {
    static UNIQUE: AtomicU32 = AtomicU32::new(1);
    let mut things = Vec::new();
    let mut add = |object: FormId, random: &mut Random| {
        for _ in 0..1 + random.below(3) {
            let mut particulars = Particulars::default();
            let item = &mut particulars.item;
            if chance(random, 4) {
                item.set_health(random.below(30) as f32 * 0.05);
            }
            if chance(random, 6) {
                item.favorite_key = Some(random.below(4) as i8);
            }
            if chance(random, 8) {
                item.rename(["Steel", "Old Friend"][random.below(2) as usize]);
            }
            if chance(random, 10) {
                let number = UNIQUE.fetch_add(1, Relaxed) as u16;
                particulars.unique = Some(UniqueNumber { number: number.max(1), container: FormId(0x900) });
            }
            let has_places = Buildable::find(forms, object).is_some();
            if has_places && chance(random, 5) {
                let all: Vec<_> = forms.enchantments.iter().map(|form| form.id).collect();
                item_enchant(&mut particulars, pick(&all, random));
            }
            if has_places && !chance(random, 3) {
                particulars.assembly = some_assembly(object, random, forms);
            }
            things.push((object, Stack { count: 1 + random.below(3), marks: Marks::empty(), particulars }));
        }
    };
    let others = [
        forms.lights.iter().filter(|light| light.data.flags & 1 << 1 != 0).map(|form| form.id).collect::<Vec<_>>(),
        forms.ingestibles.iter().map(|form| form.id).collect(),
        forms.misc_items.iter().map(|form| form.id).collect(),
        forms.books.iter().map(|form| form.id).collect(),
        forms.ammo.iter().map(|form| form.id).collect(),
    ];
    // What comes first counts more in some rules, so that not all of them may be behind armor and weapons.
    let (before, after) = others.split_at(random.below(others.len() as u32) as usize);
    for all in before.iter().filter(|all| !all.is_empty()) {
        add(pick(all, random), random);
    }
    let weapons: Vec<_> = forms.weapons.iter().collect();
    // Few weapons are for one hand, or are loaded with cells.
    let is_special = |weapon: &&&Form<Weapon>| {
        let data = &weapon.data;
        let is_for_one =
            data.equipment.slot.and_then(|slot| forms.get(slot)).is_some_and(|slot| slot.data.parents.len() < 2);
        is_for_one || data.stats.ammo.and_then(|ammo| forms.get(ammo)).is_some_and(|ammo| ammo.data.health > 0)
    };
    let special: Vec<_> = weapons.iter().filter(is_special).copied().collect();
    for _ in 0..3 + random.below(4) {
        let weapon = pick(if chance(random, 3) { &special } else { &weapons }, random);
        add(weapon.id, random);
        if let Some(ammo) = weapon.data.stats.ammo.filter(|ammo| forms.get(*ammo).is_some())
            && !chance(random, 4)
        {
            add(ammo.id, random);
        }
    }
    let armor: Vec<_> = forms.armor.iter().filter(|armor| armor.data.body_parts != 0).map(|form| form.id).collect();
    // What only covers one part, such as a hat.
    let small: Vec<_> =
        armor.iter().copied().filter(|id| forms.armor.get(*id).unwrap().data.body_parts.is_power_of_two()).collect();
    for _ in 0..3 + random.below(5) {
        add(pick(if chance(random, 3) { &small } else { &armor }, random), random);
    }
    for all in after.iter().filter(|all| !all.is_empty()) {
        add(pick(all, random), random);
    }
    things
}

fn item_enchant(particulars: &mut Particulars, magic: FormId) {
    particulars.item.enchantment = Some((Link::new(magic), 10));
}

fn some_assembly(object: FormId, random: &mut Random, forms: &Forms) -> Option<Assembly> {
    let buildable = Buildable::find(forms, object)?;
    let mut assembly = Assembly::default();
    for _ in 0..1 + random.below(4) {
        let labels = Carried::find(forms, object)?.labels(Some(&assembly), forms).into_owned();
        let fits = |part: &&Form<Part>| assembly.can_have(&part.data, buildable, &labels, forms);
        let fitting: Vec<_> = forms.parts.iter().filter(fits).map(|part| Link::new(part.id)).collect();
        if fitting.is_empty() {
            break;
        }
        let part = pick(&fitting, random);
        assembly.attach(Attached { part, index: 0, rank: 1, is_disabled: false }, buildable, forms);
    }
    (!assembly.parts.is_empty()).then_some(assembly)
}
