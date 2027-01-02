//! The player with their things, and the game's data for the Pip-Boy.

use std::{
    collections::BTreeSet,
    ffi::c_void,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use f4_core::{name::Name, random::Random};
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, Forms, Link,
    actor_value::ActorValue,
    combat::DamageType,
    component::Component,
    equipment::Ammo,
    instance::{MadeArmor, MadeWeapon},
    keyword::Keyword,
    load_order::{Plugin, Slot},
    magic::{AppliedEffect, Enchantment, MagicEffect},
};
use f4_gameplay::inventory::{Marks, Stack};
use f4_oracle::game::Game;
use f4_ui::{
    items::{
        Judge, KnownForms, Object, Thing,
        card::{Numbers, Ratings},
    },
    pipboy::items::{Change, Stock, card::Rules},
};

use super::{
    Address, call,
    loaded::Loaded,
    player::{Both, IS_IN_POWER_ARMOR, Player, mixed, some_particulars, with_player},
    read, write, zeros,
};

/// Where the game has its interface for inventories.
pub const INTERFACE: usize = 0x1_458d_4980;
/// Where the game has all data of the Pip-Boy.
const PIPBOY_DATA: usize = 0x1_458d_0af0;
/// The number by which the game finds the player, which is also their place among all handles.
pub const PLAYER: u32 = 1;

/// Changes which things and components the player looks for.
pub static LOOKS_FOR: AtomicU32 = AtomicU32::new(0);
/// Whether a holotape plays.
pub static PLAYS_HOLOTAPE: AtomicBool = AtomicBool::new(false);
/// The player's health without any wound, and the wounds.
const HEALTH: f32 = 120.0;
const WOUNDS: f32 = -35.5;

fn is_looked_for(id: FormId) -> bool {
    mixed(&[id.0, LOOKS_FOR.load(Relaxed)]).is_multiple_of(3)
}

extern "win64" fn is_tagged(_: Address, object: Address) -> bool {
    is_looked_for(FormId(read(object, 0x14)))
}

extern "win64" fn plays_holotape(_: Address, _: bool) -> bool {
    PLAYS_HOLOTAPE.load(Relaxed)
}

/// What somebody says on a holotape, which does not pause.
extern "win64" fn scene(_: Address) -> Address {
    static SCENE: [u64; 8] = [0; 8];
    SCENE.as_ptr() as Address
}

/// Makes what all groups have in common, as what they read from the game is not there.
unsafe extern "win64" fn make_group(group: usize, throttle: usize, value: usize) -> usize {
    type Make = unsafe extern "win64" fn(usize, usize, usize) -> usize;
    // SAFETY: the signature of the constructor of `PipboyDataGroup`, and the game gives it what it gives to groups.
    unsafe { std::mem::transmute::<usize, Make>(0x1_40c0_5010)(group, throttle, value) }
}

/// Whether the game is in survival mode, and `PlayerCharacter::GetDifficultyLevel`.
pub static IS_SURVIVAL: AtomicBool = AtomicBool::new(false);
extern "win64" fn difficulty(_: Address) -> u32 {
    if IS_SURVIVAL.load(Relaxed) { 6 } else { 2 }
}

extern "win64" fn nothing() -> usize {
    0
}

/// The functions that are replaced for the list.
pub fn replacements() -> Vec<(usize, *const c_void)> {
    /// The constructors of all groups but that of the things.
    const GROUPS: [usize; 10] = [
        0x1_40c4_05b0,
        0x1_40c3_f890,
        0x1_40c3_3450,
        0x1_40c3_50a0,
        0x1_40c4_7d90,
        0x1_40c1_db40,
        0x1_40c2_3490,
        0x1_40c4_b8a0,
        0x1_40c3_ae40,
        0x1_40c4_4370,
    ];
    /// What listens to the game, whose events the tests give to the list by themselves, and the models of favorites.
    const NOBODY: [usize; 12] = [
        0x1_403f_b380,
        0x1_40e9_60d0,
        0x1_401a_8a00,
        0x1_40e9_6820,
        0x1_40c1_ae50,
        0x1_40c1_b000,
        0x1_40c1_b1b0,
        0x1_40c1_b360,
        0x1_40c1_b510,
        0x1_40c1_b6c0,
        0x1_4127_11c0,
        // `TaskQueueInterface::QueueInventoryItemStackUpdated`, which tells menus later.
        0x1_40d6_0120,
    ];
    let mut all = vec![
        // `FavoritesManager::IsComponentFavorite` and `DoesItemProvideComponentForFavoritedItem`.
        (0x1_4127_0710, is_tagged as *const c_void),
        (0x1_4127_07b0, is_tagged as *const c_void),
        // `PlayerCharacter::IsHolotapePlaying` and `BGSNote::GetNoteScene`.
        (0x1_40eb_99d0, plays_holotape as *const c_void),
        (0x1_4056_ea70, scene as *const c_void),
        (0x1_40eb_06b0, difficulty as *const c_void),
    ];
    all.extend(GROUPS.map(|group| (group, make_group as *const c_void)));
    all.extend(NOBODY.map(|function| (function, nothing as *const c_void)));
    all
}

/// Default objects that only the Pip-Boy asks for.
const OBJECTS: [(usize, &str); 46] = [
    (0x1_459d_cf48, "KeywordBasicRifle_DO"),
    (0x1_459d_d0d0, "KeywordMissileLauncher_DO"),
    (0x1_459d_d108, "KeywordFatman_DO"),
    (0x1_459d_d140, "KeywordMinigun_DO"),
    (0x1_459d_d178, "KeywordGatlingLaser_DO"),
    (0x1_459d_d1b0, "KeywordCryolator_DO"),
    (0x1_459d_d1e8, "KeywordFlamer_DO"),
    (0x1_459d_d220, "KeywordFlareGun_DO"),
    (0x1_459d_d258, "KeywordGammaGun_DO"),
    (0x1_459d_d290, "KeywordJunkJet_DO"),
    (0x1_459d_d2c8, "KeywordRailwayRifle_DO"),
    (0x1_459d_d300, "KeywordSyringer_DO"),
    (0x1_459d_d338, "KeywordBroadsider_DO"),
    (0x1_459d_d370, "KeywordAlienBlaster_DO"),
    (0x1_459d_d3a8, "KeywordRipper_DO"),
    (0x1_459d_d3e0, "KeywordShishkebab_DO"),
    (0x1_459d_d418, "KeywordBottlecapMine_DO"),
    (0x1_459d_d450, "KeywordCryoGrenade_DO"),
    (0x1_459d_d488, "KeywordCryoMine_DO"),
    (0x1_459d_d4c0, "KeywordPulseGrenade_DO"),
    (0x1_459d_d4f8, "KeywordPulseMine_DO"),
    (0x1_459d_d530, "KeywordPlasmaGrenade_DO"),
    (0x1_459d_d568, "KeywordPlasmaMine_DO"),
    (0x1_459d_d5a0, "KeywordMolotovCocktail_DO"),
    (0x1_459d_d5d8, "KeywordNukaGrenade_DO"),
    (0x1_459d_cf10, "KeywordShotgun_DO"),
    (0x1_459d_cf80, "KeywordAssaultRifle_DO"),
    (0x1_459d_cfb8, "KeywordGaussRifle_DO"),
    (0x1_459d_cff0, "KeywordLaserMusket_DO"),
    (0x1_459d_cea0, "KeywordLaserType_DO"),
    (0x1_459d_ced8, "KeywordPlasmaType_DO"),
    (0x1_459d_d028, "Keyword1HMeleeWeap_DO"),
    (0x1_459d_d060, "Keyword2HMeleeWeap_DO"),
    (0x1_459d_d098, "KeywordH2HWeap_DO"),
    (0x1_459d_ce68, "KeywordBasicPistol_DO"),
    (0x1_459d_c9d0, "HardcoreDiseaseEffectKeyword_DO"),
    (0x1_459d_c960, "HardcoreHungerEffectKeyword_DO"),
    (0x1_459d_c928, "HardcoreSleepEffectKeyword_DO"),
    (0x1_459d_c998, "HardcoreThirstEffectKeyword_DO"),
    (0x1_459d_ca08, "HardcoreAdrenalineEffectKeyword_DO"),
    (0x1_459d_cb90, "StimpackObject_DO"),
    (0x1_459d_cbc8, "SuperStimpackObject_DO"),
    (0x1_459d_cd18, "StealthBoyObject_DO"),
    (0x1_458d_e9a8, "PowerArmorFrameKeyword_DO"),
    (0x1_459d_d8b0, "VaultSuit_DO"),
    (0x1_459d_cc00, "RadAwayObject_DO"),
];

/// The same for those that have four letters, and their places in the game's list.
const KEYS: [(usize, [u8; 4]); 10] = [
    (0xc20, *b"MIIK"),
    (0xc28, *b"GRIK"),
    (0xc30, *b"CHIK"),
    (0xc38, *b"ALIK"),
    (0xc40, *b"FOIK"),
    (0xc48, *b"RKIK"),
    (0xc50, *b"MBIK"),
    (0xc58, *b"GLIK"),
    (0xc60, *b"HEIK"),
    (0xc68, *b"CLIK"),
];

/// The form that a default object means.
pub fn default_object(name: &str, forms: &Forms) -> Option<FormId> {
    Some(forms.default_objects.get(forms.named(Name::new(name))?)?.data.form?.id)
}

/// The labels that decide about the pictures of favorites.
pub fn labels_for_pictures(forms: &Forms) -> Vec<Link<Keyword>> {
    let named = OBJECTS.iter().filter_map(|(_, name)| default_object(name, forms));
    let lists = forms.default_object_lists.iter();
    let keyed =
        lists.flat_map(|list| KEYS.iter().filter_map(|(_, key)| *list.data.forms.get(key)?).map(|form| form.id));
    named.chain(keyed).map(Link::new).filter(|label| forms.keywords.get(label.id).is_some()).collect()
}

fn set_default_objects(loaded: &Loaded, game: &Game) {
    /// Where a default object has its form.
    const FORM: usize = 0x20;
    let forms = &loaded.forms;
    for (object, name) in OBJECTS {
        // Plugins have a form for most of them, and the game has nothing for the others.
        let form = default_object(name, forms).map_or(0, |form| loaded.address(form));
        // SAFETY: the game has a pointer to a form there.
        unsafe { *game.global::<Address>(object + FORM) = form };
    }
    let list = call!(game, 0x1_4006_b2a0, fn() -> Address);
    for (place, key) in KEYS {
        let form = forms.default_object_lists.iter().filter_map(|list| *list.data.forms.get(&key)?).next_back();
        write(list, place, form.map_or(0, |form| loaded.address(form.id)));
    }
}

/// The functions of the player that give actor values and what changes them for now.
fn actor_values() -> *const usize {
    extern "win64" fn value(_: Address, value: Address) -> f32 {
        /// The actor value for health.
        const ID: u32 = 0x2d4;
        if read::<u32>(value, 0x14) == ID {
            HEALTH + WOUNDS
        } else {
            f32::from_bits(super::player::ARMOR_FACTOR.load(Relaxed))
        }
    }
    extern "win64" fn modifier(_: Address, kind: u32, _: Address) -> f32 {
        const DAMAGE: u32 = 2;
        assert_eq!(kind, DAMAGE);
        WOUNDS
    }
    let mut table = [nothing as *const () as usize; 16];
    table[1] = value as *const () as usize;
    table[7] = modifier as *const () as usize;
    vec![table].leak().as_ptr().cast()
}

/// Does something while the game has a player with a number, an interface for inventories, and default objects.
pub fn with_stage(action: impl FnOnce(&'static Loaded, &Game, Address)) {
    /// Where the game has the number of the player, and the player once more.
    const PLAYER_NUMBER: usize = 0x1_45aa_4390;
    const PLAYER_REFERENCE: usize = 0x1_459d_6fd0;
    /// Objects of which there is only one: those for favorites, for what is worn, for the arm with the Pip-Boy and for
    /// what the player does.
    const SINGLE: [usize; 4] = [0x1_45a5_fc90, 0x1_459d_75c8, 0x1_459d_9dd0, 0x1_459d_a218];

    with_player(|loaded, game, player| {
        set_default_objects(loaded, game);
        IS_IN_POWER_ARMOR.store(false, Relaxed);
        write(player, 0x20, vec![nothing as *const () as usize; 0x100].leak().as_ptr());
        write(player, 0x58, actor_values());
        write(player, 0x100, call!(game, 0x1_4008_0750, fn(Address) -> Address, zeros(0x28)));
        give_handle(player, PLAYER, game);
        let interface = call!(game, 0x1_40d4_5280, fn(Address) -> Address, zeros(0xd0));
        // SAFETY: the game has pointers and a number there.
        unsafe {
            *game.global::<Address>(INTERFACE) = interface;
            *game.global::<u32>(PLAYER_NUMBER) = PLAYER;
            *game.global::<Address>(PLAYER_REFERENCE) = player;
            SINGLE.into_iter().for_each(|single| *game.global::<Address>(single) = zeros(0x1000));
        }
        action(loaded, game, player);
        // SAFETY: as above.
        unsafe {
            for object in [INTERFACE, PLAYER_REFERENCE, PIPBOY_DATA].into_iter().chain(SINGLE) {
                *game.global::<Address>(object) = 0;
            }
        }
    });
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

/// The forms in a `BGSInventoryList`, in their order.
fn forms_in(list: Address) -> Vec<Address> {
    let (items, count): (Address, u32) = (read(list, 0x58), read(list, 0x68));
    (0..count as usize).map(|place| read(items, place * 16)).collect()
}

/// Changes the places of things that the game's interface keeps, as it does when something is gone or new.
fn move_places(old: &[Address], new: &[Address], game: &Game) {
    const PLACES: usize = 0xb8;
    const SIZE: usize = 12;
    const PLACE: usize = 8;
    // SAFETY: the game has a pointer there.
    let interface = unsafe { *game.global::<Address>(INTERFACE) };
    let (places, count): (Address, u32) = (read(interface, PLACES), read(interface, PLACES + 0x10));
    for entry in (0..count as usize).map(|entry| places + entry * SIZE) {
        let form = old.get(usize::from(read::<u16>(entry, PLACE)));
        let place = form.and_then(|form| new.iter().position(|other| other == form));
        write(entry, PLACE, place.map_or(u16::MAX, |place| place as u16));
    }
}

/// The player's things, which can be changed at will: both sides get them anew each time.
pub struct Belongings {
    pub stacks: Vec<(FormId, Stack)>,
    pub both: Both,
}

impl Belongings {
    /// Nothing at all.
    pub fn new(game: &Game) -> Self {
        Self { stacks: Vec::new(), both: Both::new(game) }
    }

    /// Gives the player what the list says now.
    pub fn hand_over(&mut self, player: Address, loaded: &Loaded, game: &Game) {
        // Nobody wears two of a kind.
        let mut worn = BTreeSet::new();
        for (object, stack) in self.stacks.iter_mut().filter(|(_, stack)| stack.is_worn()) {
            if !worn.insert(*object) {
                stack.marks.remove(Marks::WORN);
            }
        }
        let old = forms_in(self.both.theirs);
        self.both = Both::new(game);
        for (object, stack) in &self.stacks {
            self.both.add(*object, stack.clone(), loaded, game);
        }
        write(player, 0xf8, self.both.theirs);
        move_places(&old, &forms_in(self.both.theirs), game);
    }

    /// Adds some stacks of something that one can have.
    pub fn add(&mut self, object: FormId, random: &mut Random, forms: &Forms) {
        for _ in 0..1 + random.below(3) {
            let mut particulars = some_particulars(object, random, forms);
            if forms.misc_items.get(object).is_some() {
                // Nobody can rename junk. The original loses track of what it is made of then.
                particulars.item.name = None;
            }
            let marks = match random.below(8) {
                0 => Marks::IS_TEMPORARY,
                1 | 2 if forms.weapons.get(object).is_some() => {
                    // What is only held in another place than the first is a test of its own.
                    Marks::from_bits_retain([1, 3][random.below(2) as usize])
                }
                1 | 2 if forms.armor.get(object).is_some() => Marks::FIRST_SLOT,
                // Only clothes are taken off for now.
                3 if forms.armor.get(object).is_some() => Marks::WEAR_AGAIN,
                _ => Marks::empty(),
            };
            self.stacks.push((object, Stack { count: 1 + random.below(5), marks, particulars }));
        }
    }

    /// All kinds of things that are there, each once.
    pub fn kinds(&self) -> Vec<FormId> {
        self.both.ours.held().iter().map(|held| held.object()).collect()
    }
}

/// What one can have, by type. Junk, drugs and ammunition of weapons come up more often than others.
pub fn some_object(random: &mut Random, loaded: &Loaded, belongings: &Belongings) -> FormId {
    let forms = &loaded.forms;
    let known = KnownForms::find(forms);
    let any = |random: &mut Random, all: Vec<FormId>| all[random.below(all.len() as u32) as usize];
    match random.below(14) {
        0..3 => any(random, forms.weapons.iter().map(|form| form.id).collect()),
        3..6 => any(random, forms.armor.iter().map(|form| form.id).collect()),
        6 => any(random, forms.ingestibles.iter().map(|form| form.id).collect()),
        7 => {
            // What has places of its own in the list, and a syringe.
            let syringe = forms
                .ingestibles
                .iter()
                .find(|form| known.syringer_ammo.is_some_and(|label| form.data.magic.keywords.0.contains(&label)));
            let special = ["StimpackObject_DO", "RadAwayObject_DO", "SuperStimpackObject_DO", "StealthBoyObject_DO"];
            let special = special.into_iter().filter_map(|name| default_object(name, forms));
            any(random, special.chain(syringe.map(|form| form.id)).collect())
        }
        8 => any(random, forms.ammo.iter().map(|form| form.id).collect()),
        9 => {
            // What a weapon of the player shoots.
            let weapons = belongings.stacks.iter().filter_map(|(object, _)| forms.weapons.get(*object));
            let ammo: Vec<_> = weapons.filter_map(|weapon| Some(weapon.data.stats.ammo?.id)).collect();
            let ammo: Vec<_> = ammo.into_iter().filter(|ammo| forms.ammo.get(*ammo).is_some()).collect();
            if ammo.is_empty() {
                any(random, forms.ammo.iter().map(|form| form.id).collect())
            } else {
                any(random, ammo)
            }
        }
        10..12 => {
            let junk = forms.misc_items.iter().filter(|form| !form.data.components.is_empty());
            any(random, junk.map(|form| form.id).collect())
        }
        12 => any(random, forms.misc_items.iter().map(|form| form.id).collect()),
        _ => {
            let books = forms.books.iter().map(|form| form.id);
            let keys = forms.keys.iter().map(|form| form.id);
            any(random, books.chain(keys).chain(forms.holotapes.iter().map(|form| form.id)).collect())
        }
    }
}

/// The player as the port sees them, who looks for other things from time to time.
pub struct Watcher<'a>(Player<'a>);

macro_rules! as_the_player {
    ($($name:ident($($argument:ident: $type:ty),*) -> $result:ty;)*) => {
        impl Judge for Watcher<'_> {
            $(fn $name(&self, $($argument: $type),*) -> $result {
                self.0.$name($($argument),*)
            })*
            fn is_tagged(&self, component: Link<Component>) -> bool {
                is_looked_for(component.id)
            }
        }
    };
}
as_the_player! {
    damage(weapon: &MadeWeapon<'_>, health: Option<f32>) -> f32;
    rate(weapon: &MadeWeapon<'_>) -> f32;
    range(weapon: &MadeWeapon<'_>) -> f32;
    accuracy(weapon: &MadeWeapon<'_>) -> f32;
    added_damage_factor(weapon: &MadeWeapon<'_>) -> f32;
    damage_type_factor(weapon: &MadeWeapon<'_>, kind: Link<DamageType>) -> f32;
    enchantment_strength(enchantment: Link<Enchantment>, magnitude: f32) -> f32;
    armor_factor() -> f32;
    armor_bonus(armor: &MadeArmor<'_>, health: f32) -> f32;
    armor_rating(armor: &MadeArmor<'_>, rating: f32) -> f32;
    is_in_power_armor() -> bool;
    shots(ammo: Link<Ammo>) -> u32;
    has_loaded_things() -> bool;
    is_affected(effect: &AppliedEffect, base: &MagicEffect) -> bool;
    changed_value(effect: &AppliedEffect) -> Option<Link<ActorValue>>;
    effect(magic: FormId, effect: &AppliedEffect, base: &MagicEffect) -> [f32; 2];
    description(effect: &AppliedEffect, strength: [f32; 2]) -> String;
}

/// What the list knows of the game, in the port.
pub struct Shelf<'a> {
    pub forms: &'a Forms,
    pub both: &'a Both,
    pub judge: Watcher<'a>,
    pub changes: Vec<Change>,
}

impl<'a> Shelf<'a> {
    pub fn new(forms: &'a Forms, both: &'a Both, changes: Vec<Change>) -> Self {
        Self { forms, both, judge: Watcher(Player { forms, own: &both.ours }), changes }
    }
}

/// Whether two stacks of somebody look the same.
pub fn looks_same(both: &Both, one: &Thing<'_>, other: &Thing<'_>, forms: &Forms) -> bool {
    let held = both.ours.held().iter().find(|held| held.object() == one.object.id()).unwrap();
    let particulars = [one, other].map(|thing| &held.stacks()[usize::from(thing.stack)].particulars);
    particulars[0].looks_like(particulars[1], forms)
}

impl Stock for Shelf<'_> {
    fn forms(&self) -> &Forms {
        self.forms
    }
    fn judge(&self) -> &dyn Judge {
        &self.judge
    }
    fn things(&self) -> Vec<Thing<'_>> {
        self.both.things(self.forms)
    }
    fn changes(&self) -> &[Change] {
        &self.changes
    }
    fn looks_same(&self, one: &Thing<'_>, other: &Thing<'_>) -> bool {
        looks_same(self.both, one, other, self.forms)
    }
    fn is_tagged(&self, object: FormId) -> bool {
        is_looked_for(object)
    }
    fn unhurt_health(&self) -> f32 {
        HEALTH
    }
    fn is_in_jail(&self) -> bool {
        false
    }
    fn is_survival(&self) -> bool {
        IS_SURVIVAL.load(Relaxed)
    }
    fn plays_holotape(&self) -> bool {
        PLAYS_HOLOTAPE.load(Relaxed)
    }
}

/// Forms of a plugin that the owner does not have: a default object that means a list of forms, some others, and a
/// book that teaches a spell.
pub fn made_up(default_object: &str, listed: &[(Tag, FormId)], others: &[(Tag, FormId)], book: FormId) -> Forms {
    const OBJECT: u32 = 0xff_ff01;
    const LIST: u32 = 0xff_ff02;
    const TEACHES_SPELL: u8 = 1 << 2;
    let field = |tag: &[u8; 4], data: &[u8]| [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat();
    let record = |tag: [u8; 4], id: u32, data: &[u8]| {
        let head = [data.len() as u32, 0, id, 0, 131].map(u32::to_le_bytes);
        [&tag, head.as_flattened(), data].concat()
    };
    let name = [default_object.as_bytes(), &[0]].concat();
    let mut records = vec![
        record(*b"TES4", 0, &[]),
        record(*b"DFOB", OBJECT, &[field(b"EDID", &name), field(b"DATA", &LIST.to_le_bytes())].concat()),
        record(
            *b"FLST",
            LIST,
            &listed.iter().flat_map(|(_, id)| field(b"LNAM", &id.0.to_le_bytes())).collect::<Vec<_>>(),
        ),
        record(*b"BOOK", book.0, &field(b"DNAM", &[&[TEACHES_SPELL][..], &[0; 12]].concat())),
    ];
    records.extend(listed.iter().chain(others).map(|(tag, id)| record(tag.0, id.0, &[])));
    let plugin = Plugin { name: String::new(), header: Header::default(), slot: Slot::Normal(0), masters: vec![] };
    let mut forms = Forms::default();
    forms.load(&plugin, &records.concat(), None).unwrap();
    forms
}

/// What decides about cards, for both.
pub fn rules(game: &Game, seed: u32) -> Rules {
    let (ratings, mut numbers): (Ratings, Numbers) = (game.settings(seed), game.settings(seed));
    if numbers.battery_capacity < 0.0 {
        // The card of a fusion core says 0 then, and the game a number beyond four billions. `items::card` decides that.
        numbers = game.settings(0);
    }
    Rules { ratings, numbers, at_most: "Max %s".into() }
}

/// The game's list of things in the Pip-Boy.
pub struct Theirs<'a> {
    pub game: &'a Game,
    /// The `PipboyInventoryData`.
    pub data: Address,
}

/// What listens to events of one kind, as its place in the list.
#[derive(Clone, Copy)]
pub enum Listener {
    Things = 0x98,
    Worn = 0xa0,
    Values = 0xa8,
    Entries = 0xb0,
    Perks = 0xb8,
    Favorites = 0xc0,
    Holotape = 0xc8,
    Thing = 0xd0,
    Components = 0xd8,
    Difficulty = 0xe0,
}

impl<'a> Theirs<'a> {
    /// A list that is empty.
    pub fn new(game: &'a Game) -> Self {
        /// The number that the next value of the tree gets.
        const NEXT: usize = 0x1_45a6_9d70;
        const ITEMS: usize = 0x358;
        // SAFETY: a number of the game.
        unsafe { *game.global::<u32>(NEXT) = 0 };
        let manager = zeros(0x1000);
        call!(game, 0x1_40c0_5b80, fn(Address) -> Address, manager);
        // SAFETY: the game has a pointer there.
        unsafe { *game.global::<Address>(PIPBOY_DATA) = manager };
        Self { game, data: manager + ITEMS }
    }

    pub fn fill(&self) {
        /// What the list is sorted by, which stays the same when another game begins.
        const SORTING: usize = 0x1_45a6_9310;
        // SAFETY: a number of the game.
        unsafe { *self.game.global::<u32>(SORTING) = 0 };
        call!(self.game, 0x1_40c0_b920, fn(Address, bool), self.data, false);
    }

    /// The object in the tree with all about things.
    pub fn group(&self) -> Address {
        read(self.data, 0xe8)
    }

    /// Gives an event to the function that listens to it.
    pub fn tell<T>(&self, listener: Listener, event: &T) {
        let listener = self.data + listener as usize;
        // The second function of what listens takes the event.
        let function: usize = read(read(listener, 0), 8);
        call!(self.game, function, fn(Address, &T, usize) -> u32, listener, event, 0);
    }

    /// Writes cards anew that other numbers made wrong, as in each frame.
    pub fn rewrite_cards(&self) {
        call!(self.game, 0x1_40c0_c3d0, fn(Address, bool), self.data, true);
    }

    pub fn sort(&self, by: u32) {
        call!(self.game, 0x1_40c0_c100, fn(Address, u32), self.data, by);
    }
}

/// The form of a thing of the player in the game.
pub fn their_form(object: FormId, loaded: &Loaded) -> Address {
    loaded.address(object)
}

/// Whether anybody can have it.
pub fn is_thing(object: FormId, forms: &Forms) -> bool {
    Object::find(forms, object).is_some()
}
