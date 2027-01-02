//! The player for both: made-up numbers, things of the owner's plugins, and effects of their magic.

use std::{
    collections::{BTreeMap, HashMap},
    ffi::{CStr, CString, c_char, c_void},
    sync::{
        Mutex, Once, OnceLock,
        atomic::{AtomicI32, AtomicU32, Ordering::Relaxed},
    },
};

use f4_core::{name::Name, random::Random};
use f4_forms::{
    Form, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::DamageType,
    component::Component,
    equipment::{Ammo, Weapon},
    instance::{Assembly, MadeArmor, MadeWeapon},
    magic::{AppliedEffect, Enchantment, MagicEffect, SpellKind},
    perk::Perk,
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use f4_ui::{
    Movie, Value,
    items::{Judge, Thing, Worn},
    movie,
    pipboy::person::{
        Changes, Load, Medicine, News, Person, Ranks, Time,
        effects::{Cause, EffectKey, LastingEffect},
    },
};

use super::{
    Address,
    loaded::Loaded,
    locked,
    player::{self, ARMOR_FACTOR, Both, mixed},
    read, trees,
    values::{Raw, THEIRS, Tree},
    write, zeros,
};

/// The forms of the medicine, in the order of [`Medicine::ALL`].
pub const MEDICINE: [FormId; 2] = [FormId(0x2_3736), FormId(0x2_3742)];
/// The actor value that multiplies how much armor stops.
const ARMOR_PERKS: FormId = FormId(0x2fe);

/// What both know about the player.
#[derive(Clone, Debug)]
pub struct World {
    pub values: HashMap<FormId, f32>,
    pub changes: HashMap<FormId, Changes>,
    pub load: Load,
    pub caps: u32,
    pub medicine: [u32; 2],
    pub level: u32,
    pub level_share: f32,
    pub perk_points: u8,
    pub name: &'static CStr,
    pub time: Time,
    pub health_gain: f32,
    /// The weapon that stands for fists.
    pub fists: Address,
    pub effects: Vec<MadeEffect>,
    /// The thing in the player's inventory that the game asks for by its number.
    pub asked: Address,
    /// Whether the game wants to hear of each frame, as the player gets health back.
    pub hears_frames: bool,
}

/// The number of the difficulty that the player chose.
pub static DIFFICULTY: AtomicI32 = AtomicI32::new(2);

static WORLD: Mutex<Option<World>> = Mutex::new(None);

/// Looks at the player, or changes them.
pub fn with_world<R>(action: impl FnOnce(&mut World) -> R) -> R {
    action(locked(&WORLD).as_mut().expect("a player"))
}

/// An effect that works on the player.
#[derive(Clone, Copy, Debug)]
pub struct MadeEffect {
    /// The `ActiveEffect`.
    pub address: Address,
    key: EffectKey,
    source: Source,
    /// Its place among the effects of its magic.
    place: usize,
    /// Whether its conditions are true.
    pub is_active: bool,
    casting_source: u32,
    /// The drug that an addiction is to.
    drug: FormId,
}

/// Magic that effects come from.
#[derive(Clone, Copy, Debug)]
struct Source {
    id: FormId,
    title: &'static str,
    effects: &'static [AppliedEffect],
    cause: Option<Cause>,
}

impl MadeEffect {
    /// Where an effect has its flags, and the one for not working now.
    const FLAGS: usize = 0x84;
    const IS_INACTIVE: u32 = 1 << 15;

    fn some(number: u32, random: &mut Random, loaded: &'static Loaded) -> Self {
        let sources = sources(loaded);
        let source = sources[random.below(sources.len() as u32) as usize];
        let place = random.below(source.effects.len() as u32) as usize;
        let drugs: Vec<_> = loaded.forms.ingestibles.iter().take(40).map(|form| form.id).collect();
        let effect = Self {
            address: zeros(0x100),
            key: EffectKey(number),
            source,
            place,
            is_active: random.below(4) != 0,
            casting_source: random.below(4),
            drug: drugs[random.below(drugs.len() as u32) as usize],
        };
        let magic = loaded.address(source.id);
        write(effect.address, 0x8, 1_000_u32);
        write(effect.address, 0x48, magic);
        write(effect.address, 0x50, effects_of(magic)[place]);
        write(effect.address, 0x70, loaded.address(effect.drug));
        write(effect.address, 0x90, effect.casting_source);
        effect.write_flags();
        effect
    }

    pub fn write_flags(&self) {
        write(self.address, Self::FLAGS, if self.is_active { 0 } else { Self::IS_INACTIVE });
    }

    pub fn key(&self) -> EffectKey {
        self.key
    }
}

/// The effects of some magic of the game.
fn effects_of(magic: Address) -> Vec<Address> {
    const EFFECTS: usize = 0x98;
    // SAFETY: all magic has a list of its effects there.
    unsafe { GameForm { address: magic }.array(EFFECTS) }
}

/// All magic that has effects. That with experience and stimpaks is there more often, as there is little of it.
fn sources(loaded: &'static Loaded) -> &'static [Source] {
    static SOURCES: OnceLock<Vec<Source>> = OnceLock::new();
    SOURCES.get_or_init(|| {
        let forms = &loaded.forms;
        let source = |id, magic: &'static f4_forms::magic::Magic, cause| Source {
            id,
            title: magic.title.as_deref().unwrap_or_default(),
            effects: &magic.effects,
            cause,
        };
        let food = forms
            .ingestibles
            .iter()
            .map(|form| source(form.id, &form.data.magic, form.data.addiction.map(|_| Cause::AddictiveDrug)));
        let spells = forms.spells.iter().filter(|form| form.data.kind != Some(SpellKind::Potion)).map(|form| {
            let is_addiction = form.data.kind == Some(SpellKind::Addiction);
            source(form.id, &form.data.magic, is_addiction.then_some(Cause::Addiction))
        });
        let has_same_effects = |source: &Source| {
            let theirs = effects_of(loaded.address(source.id));
            let base = |effect: &Address| FormId(read(read(*effect, 0x10), 0x14));
            !source.effects.is_empty()
                && theirs.iter().map(base).eq(source.effects.iter().map(|effect| effect.effect.id))
        };
        let all: Vec<_> = food.chain(spells).filter(has_same_effects).collect();
        let is_rare = |source: &&Source| {
            source.effects.iter().filter_map(|effect| forms.get(effect.effect)).any(|effect| {
                effect.data.archetype == Some(f4_forms::magic::Archetype::Stimpak)
                    || effect.data.value.is_some_and(|value| value.id == FormId(0x2c9))
            })
        };
        let rare: Vec<_> = all.iter().filter(is_rare).copied().collect();
        let addictions: Vec<_> = all.iter().filter(|source| source.cause.is_some()).copied().collect();
        let often = |some: &[Source]| some.iter().copied().cycle().take(all.len() / 6).collect::<Vec<_>>();
        assert!(!rare.is_empty() && !addictions.is_empty());
        [often(&rare), often(&addictions), all.clone()].concat()
    })
}

const NAMES: [&CStr; 3] = [c"Nora", c"Nate", c"The Sole Survivor"];

fn some_number(random: &mut Random) -> f32 {
    [0.0, 1.0, 7.9, -3.5, 0.00005, 250.0, 620.0, 1_000.0][random.below(8) as usize]
}

impl World {
    pub fn some(random: &mut Random, loaded: &Loaded) -> Self {
        let mut world = Self {
            values: HashMap::new(),
            changes: HashMap::new(),
            load: Load::default(),
            caps: 0,
            medicine: [0; 2],
            level: 1 + random.below(90),
            level_share: 0.25,
            perk_points: 0,
            name: NAMES[0],
            time: Time { year: 2287, month: 10, day: 23, hour: 9.5 },
            health_gain: 0.0,
            fists: loaded.address(fists(&loaded.forms).id),
            effects: Vec::new(),
            asked: 0,
            hears_frames: false,
        };
        world.change_load(random);
        world.change_counts(random);
        world.change_points(random);
        world.change_name(random);
        world
    }

    /// Gives an actor value another number, and other changes.
    pub fn change_value(&mut self, value: FormId, random: &mut Random) {
        self.values.insert(value, some_number(random));
        let [permanent, temporary, damage] = [(); 3].map(|()| some_number(random));
        self.changes.insert(value, Changes { permanent, temporary, damage: -damage });
        self.level_share = random.below(100) as f32 * 0.01;
    }

    pub fn change_load(&mut self, random: &mut Random) {
        self.load = Load { weight: random.below(400) as f32 * 0.5, most: 200.0 + random.below(9) as f32 * 10.0 };
    }

    pub fn change_counts(&mut self, random: &mut Random) {
        self.caps = random.below(3) * 1_000 + random.below(2);
        self.medicine = [random.below(4), random.below(4)];
    }

    pub fn change_points(&mut self, random: &mut Random) {
        self.level += 1;
        self.perk_points = [0, 1, 255][random.below(3) as usize];
    }

    pub fn change_name(&mut self, random: &mut Random) {
        self.name = NAMES[random.below(3) as usize];
    }

    /// Lets a frame pass: mostly less than a minute, and sometimes a day.
    pub fn go_on(&mut self, random: &mut Random) {
        self.time.hour += [0.001, 0.01, 0.3][random.below(3) as usize];
        if random.below(6) == 0 {
            self.time.day = self.time.day % 30 + 1;
            self.time.month = self.time.month % 12 + 1;
            self.time.year += 1;
            self.time.hour = random.below(24) as f32 + 0.75;
        }
        self.health_gain = [0.0, 0.00005, 0.02, -0.5][random.below(4) as usize];
    }

    /// Lets something work on the player from now on.
    pub fn add_effect(&mut self, random: &mut Random, loaded: &'static Loaded) -> MadeEffect {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let effect = MadeEffect::some(NEXT.fetch_add(1, Relaxed), random, loaded);
        self.effects.push(effect);
        effect
    }
}

/// The weapon that stands for fists here: the first one that needs no ammunition.
fn fists(forms: &Forms) -> &Form<Weapon> {
    forms.weapons.iter().find(|form| form.data.stats.ammo.is_none() && form.data.stats.damage > 0).unwrap()
}

/// The number of the picture of a thing or of magic.
fn icon_of(id: FormId) -> u32 {
    /// Two kinds of weapons, grenades and mines at both ends and around them, food, and no picture.
    const ICONS: [u32; 9] = [2, 12, 29, 30, 40, 41, 54, 55, 59];
    ICONS[mixed(&[id.0, 5]) as usize % ICONS.len()]
}

/// The short name of the actor value that an effect changes.
fn label_of(effect: FormId) -> &'static CStr {
    [c"", c"", c"HP", c"Max AP", c"Str"][mixed(&[effect.0, 9]) as usize % 5]
}

fn id_of(form: Address) -> FormId {
    FormId(if form == 0 { 0 } else { read(form, 0x14) })
}

// Stand-ins for functions of the game.

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn some_place() -> Address {
    static ROOM: [u64; 64] = [0; 64];
    ROOM.as_ptr().addr()
}

extern "win64" fn value_now(_: Address, value: Address) -> f32 {
    match id_of(value) {
        ARMOR_PERKS => f32::from_bits(ARMOR_FACTOR.load(Relaxed)),
        id => with_world(|world| world.values.get(&id).copied().unwrap_or(0.0)),
    }
}

/// `ActorValueOwner::GetModifier`.
extern "win64" fn change(_: Address, kind: u32, value: Address) -> f32 {
    let changes = with_world(|world| world.changes.get(&id_of(value)).copied().unwrap_or_default());
    [changes.permanent, changes.temporary, changes.damage][kind as usize]
}

/// `MagicTarget::GetActiveEffectList`. The list has its effects, their number and how many go through it.
extern "win64" fn effects(_: Address) -> Address {
    let effects: Vec<_> = with_world(|world| world.effects.iter().map(|effect| effect.address).collect());
    let list = zeros(0x20);
    write(list, 0x10, effects.len() as u32);
    write(list, 0, effects.leak().as_ptr());
    list
}

extern "win64" fn load(_: Address, weight: &mut f32, most: &mut f32) {
    Load { weight: *weight, most: *most } = with_world(|world| world.load);
}

extern "win64" fn caps(_: Address) -> u32 {
    with_world(|world| world.caps)
}

extern "win64" fn count(_: Address, object: Address) -> u32 {
    let place = MEDICINE.iter().position(|medicine| *medicine == id_of(object));
    with_world(|world| world.medicine[place.expect("medicine")])
}

extern "win64" fn level(_: Address) -> u32 {
    with_world(|world| world.level)
}

extern "win64" fn level_share(_: Address, _: f32) -> f32 {
    with_world(|world| world.level_share)
}

extern "win64" fn name(_: Address) -> *const c_char {
    with_world(|world| world.name.as_ptr())
}

extern "win64" fn year(_: Address) -> u32 {
    with_world(|world| world.time.year)
}

extern "win64" fn month(_: Address) -> u32 {
    with_world(|world| world.time.month)
}

extern "win64" fn day(_: Address) -> u32 {
    with_world(|world| world.time.day)
}

extern "win64" fn hour(_: Address) -> f32 {
    with_world(|world| world.time.hour)
}

extern "win64" fn health_gain() -> f32 {
    with_world(|world| world.health_gain)
}

/// `Actor::GetUnarmedWeapon`.
extern "win64" fn unarmed_weapon(_: Address, weapon: Address) -> Address {
    write(weapon, 0, [with_world(|world| world.fists), 0]);
    weapon
}

extern "win64" fn icon(form: Address, _: Address) -> u32 {
    icon_of(id_of(form))
}

/// `PipboyInventoryData::GetAbbrev`.
extern "win64" fn label(effect: Address, text: Address) {
    set_text(text, label_of(id_of(read(effect, 0x10))));
}

/// `BSString::Set`.
pub fn set_text(text: Address, words: &CStr) {
    type Set = unsafe extern "win64" fn(Address, *const c_char, u32);
    // SAFETY: the signature is that of the original, which the game has at this address. It copies the text.
    unsafe { std::mem::transmute::<usize, Set>(0x1_4004_4040)(text, words.as_ptr(), 0) };
}

/// `PlayerCharacter::GetDifficultyLevel`.
extern "win64" fn difficulty(_: Address) -> i32 {
    DIFFICULTY.load(Relaxed)
}

/// `GFx::Value::ObjectInterface::GetElement`, for lists of objects.
extern "win64" fn element(_: Address, list: u64, index: u32, to: &mut Raw) -> bool {
    let item = locked(&THEIRS).elements(&movie::Object::new(list)).into_iter().nth(index as usize);
    let Some(Value::Object(object)) = item else { return false };
    *to = Raw::of_object(object.number() as usize);
    true
}

/// `UIUtils::CreateManagedString`.
unsafe extern "win64" fn managed_text(_: Address, to: &mut Raw, text: *const c_char) {
    // SAFETY: the game gives text that ends with a zero.
    let text = unsafe { CStr::from_ptr(text) }.to_str().unwrap();
    *to = Raw::of(&Tree::Text(text.to_owned()));
}

/// `BGSInventoryInterface::RequestInventoryItem`.
extern "win64" fn asked(_: Address, _: Address) -> Address {
    with_world(|world| world.asked)
}

extern "win64" fn hear_frames(_: Address, _: Address) {
    with_world(|world| world.hears_frames = true);
}

extern "win64" fn ignore_frames(_: Address, _: Address) {
    with_world(|world| world.hears_frames = false);
}

/// The functions with which groups join those that hear of events.
const LISTENING: [usize; 15] = [
    0x1_401a_8a00,
    0x1_403f_b380,
    0x1_40bb_8650,
    0x1_40c1_ae50,
    0x1_40c1_b1b0,
    0x1_40c1_b510,
    0x1_40c1_b6c0,
    0x1_40c3_ed60,
    0x1_40d1_d720,
    0x1_40e9_6550,
    0x1_40e9_6820,
    0x1_40e9_6ec0,
    0x1_40e9_7310,
    0x1_40b3_7720,
    0x1_40d6_d9d0,
];

/// What only these tests replace. `strength` needs one function as it was before [`player::with_player`].
fn replace(game: &mut Game) {
    let functions: [(usize, *const c_void); 25] = [
        // What tells of the figure, of points for perks and of frames.
        (0x1_40a5_74e0, some_place as *const c_void),
        (0x1_40c3_e6e0, some_place as *const c_void),
        (0x1_40c2_bf30, some_place as *const c_void),
        (0x1_420a_5b50, element as *const c_void),
        (0x1_412c_1230, managed_text as *const c_void),
        (0x1_40c2_ef10, hear_frames as *const c_void),
        (0x1_40c3_01a0, ignore_frames as *const c_void),
        (0x1_40e9_a4c0, load as *const c_void),
        (0x1_403f_a8d0, caps as *const c_void),
        (0x1_403f_b480, count as *const c_void),
        (0x1_40d7_9e90, level as *const c_void),
        (0x1_40ea_1910, level_share as *const c_void),
        (0x1_4040_bc60, name as *const c_void),
        (0x1_40d1_d9f0, year as *const c_void),
        (0x1_40d1_daa0, month as *const c_void),
        (0x1_40d1_dac0, day as *const c_void),
        (0x1_40d1_dae0, hour as *const c_void),
        (0x1_412c_1680, health_gain as *const c_void),
        (0x1_40df_fd80, unarmed_weapon as *const c_void),
        (0x1_40c0_c4a0, icon as *const c_void),
        (0x1_40c0_ce10, label as *const c_void),
        (0x1_401a_3650, asked as *const c_void),
        // `PipboyStatusData`, which only the app on a phone reads, has to go without the rest of the game.
        (0x1_40c4_52b0, nothing as *const c_void),
        (0x1_40c4_49c0, nothing as *const c_void),
        (0x1_40c4_5140, nothing as *const c_void),
    ];
    let listening = LISTENING.map(|function| (function, nothing as *const c_void));
    for (address, function) in functions.into_iter().chain(listening).chain(trees::replacements()) {
        // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
        unsafe { game.replace(address, function) };
    }
}

/// How a function of the game begins.
pub type Start = [u8; 16];

/// Changes how a function begins, and gives how it began before.
///
/// This is for functions that [`player::with_player`] replaces, when these tests want another one.
///
/// # Safety
///
/// It has to be such a start, and nobody else may run the game's code.
unsafe fn begin_with(function: usize, start: Start) -> Start {
    // SAFETY: the image is writable, and the caller vouches for the rest.
    unsafe { (function as *mut Start).replace(start) }
}

/// How a function begins that only goes on in another one.
pub fn jump_to(function: *const c_void) -> Start {
    let mut jump: Start = [0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xe0, 0xcc, 0xcc, 0xcc, 0xcc];
    jump[2..10].copy_from_slice(&function.addr().to_le_bytes());
    jump
}

/// How the function for the strength of effects begins, which `player` replaces.
static STRENGTH: Mutex<Option<Start>> = Mutex::new(None);
const STRENGTH_PLACE: usize = 0x1_40bc_4c60;

/// Lets the game have its own function for the strength of effects again, while something is done.
pub fn with_own_strength<R>(action: impl FnOnce() -> R) -> R {
    let original = locked(&STRENGTH).expect("the start of the function");
    with_start(STRENGTH_PLACE, original, action)
}

/// Lets a function of the game begin in another way, while something is done by whoever has the game.
pub fn with_start<R>(function: usize, start: Start, action: impl FnOnce() -> R) -> R {
    // SAFETY: the caller has the game, and gives the start of this function or a jump to one with its signature.
    let replaced = unsafe { begin_with(function, start) };
    let result = action();
    // SAFETY: as above.
    unsafe { begin_with(function, replaced) };
    result
}

/// Lets the game have other functions than its own, while something is done by whoever has the game.
pub fn with_all(functions: &[(usize, *const c_void)], action: &mut dyn FnMut()) {
    match functions {
        [] => action(),
        [(address, function), rest @ ..] => with_start(*address, jump_to(*function), || with_all(rest, action)),
    }
}

/// Goes through all effects of food and spells, with the magic and the effect of the game.
pub fn for_each_effect(
    loaded: &'static Loaded,
    action: &mut impl FnMut(Address, Address, &AppliedEffect, &MagicEffect, FormId),
) {
    for source in sources(loaded) {
        let magic = loaded.address(source.id);
        for (theirs, applied) in effects_of(magic).into_iter().zip(source.effects) {
            action(magic, theirs, applied, &loaded.forms.get(applied.effect).unwrap().data, source.id);
        }
    }
}

/// What forms say about themselves, by the place of their `TESDescription`. The game reads that from the plugin.
static DESCRIPTIONS: Mutex<BTreeMap<Address, CString>> = Mutex::new(BTreeMap::new());

/// Lets a form of the game say something about itself.
pub fn describe(form: Address, words: &str) {
    /// Where perks and actor values have their description.
    const PLACE: usize = 0x30;
    locked(&DESCRIPTIONS).insert(form + PLACE, CString::new(words).unwrap());
}

/// `TESDescription::Get`.
extern "win64" fn description(description: Address, text: Address, _: Address) {
    if let Some(words) = locked(&DESCRIPTIONS).get(&description) {
        set_text(text, words);
    }
}

/// Does something while the game has the player, with the forms and their object.
pub fn with_person(action: impl FnOnce(&'static Loaded, &Game, Address)) {
    static REPLACED: Once = Once::new();
    const VALUES: usize = 0x58;
    const TARGET: usize = 0x110;
    /// Where default objects for medicine have their form.
    const MEDICINE_OBJECTS: [usize; 2] = [0x1_459d_cbb0, 0x1_459d_cc20];
    /// The same for the label of the frame of power armor.
    const FRAME_OBJECT: usize = 0x1_458d_e9c8;

    {
        let mut game = game();
        REPLACED.call_once(|| {
            // SAFETY: the game is loaded.
            let start = unsafe { (STRENGTH_PLACE as *const Start).read() };
            *locked(&STRENGTH) = Some(start);
            replace(&mut game);
        });
    }
    player::with_player(|loaded, game, player| {
        let values = vec![nothing as *const () as usize; 16].leak();
        values[1] = value_now as *const () as usize;
        values[7] = change as *const () as usize;
        write(player, VALUES, values.as_ptr());
        let target = vec![nothing as *const () as usize; 16].leak();
        target[7] = effects as *const () as usize;
        write(player, TARGET, target.as_ptr());
        let forms = &loaded.forms;
        let frame = forms.default_objects.get(forms.named(Name::new("PowerArmorFrameKeyword_DO")).unwrap());
        let frame = frame.unwrap().data.form.unwrap().id;
        for (object, id) in MEDICINE_OBJECTS.into_iter().zip(MEDICINE).chain([(FRAME_OBJECT, frame)]) {
            // SAFETY: the game has a pointer to a form there.
            unsafe { *game.global::<Address>(object) = loaded.address(id) };
        }
        list_actor_values(game, loaded);
        // SAFETY: the signatures are those of `TESDescription::Get` and the one for the difficulty, and we have the game.
        unsafe {
            begin_with(0x1_4014_faf0, jump_to(description as *const c_void));
            begin_with(0x1_40eb_06b0, jump_to(difficulty as *const c_void));
        }
        *locked(&WORLD) = Some(World::some(&mut Random::new(1), loaded));
        action(loaded, game, player);
    });
}

/// Lets the game find all actor values, in the order of ours, with what they say about themselves.
fn list_actor_values(game: &Game, loaded: &Loaded) {
    const ALL_FORMS: usize = 0x1_458c_f080;
    const ACTOR_VALUES: usize = 0x998;
    let all = loaded.forms.actor_values.iter().map(|form| {
        let address = loaded.address(form.id);
        describe(address, form.data.description.as_deref().unwrap_or_default());
        address
    });
    let all: Vec<_> = all.collect();
    // SAFETY: the game has a pointer to the object with all forms there.
    let forms = unsafe { *game.global::<Address>(ALL_FORMS) };
    write(forms, ACTOR_VALUES + 0x10, all.len() as u32);
    write(forms, ACTOR_VALUES, all.leak().as_ptr());
}

/// The player as the port sees them.
pub struct Ours {
    pub loaded: &'static Loaded,
    pub own: Both,
    pub news: Vec<News>,
    /// The ranks of each perk, for the tests of perks.
    pub ranks: HashMap<FormId, Ranks>,
    /// What the page does in the game.
    pub log: Vec<String>,
}

impl Ours {
    pub fn new(loaded: &'static Loaded, own: Both) -> Self {
        Self { loaded, own, news: Vec::new(), ranks: HashMap::new(), log: Vec::new() }
    }

    fn judge(&self) -> player::Player<'_> {
        player::Player { forms: &self.loaded.forms, own: &self.own.ours }
    }
}

/// Leaves what the player makes of things to `player`.
macro_rules! judge {
    ($($name:ident($($argument:ident: $type:ty),*) $(-> $result:ty)?;)*) => {
        impl Judge for Ours {
            $(fn $name(&self, $($argument: $type),*) $(-> $result)? {
                self.judge().$name($($argument),*)
            })*
        }
    };
}
judge! {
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
    is_tagged(component: Link<Component>) -> bool;
}

impl Person for Ours {
    fn forms(&self) -> &Forms {
        &self.loaded.forms
    }

    fn news(&self) -> &[News] {
        &self.news
    }

    fn name(&self) -> &str {
        with_world(|world| world.name).to_str().unwrap()
    }

    fn value(&self, value: Link<ActorValue>) -> f32 {
        with_world(|world| world.values.get(&value.id).copied().unwrap_or(0.0))
    }

    fn changes(&self, value: Link<ActorValue>) -> Changes {
        with_world(|world| world.changes.get(&value.id).copied().unwrap_or_default())
    }

    fn load(&self) -> Load {
        with_world(|world| world.load)
    }

    fn caps(&self) -> u32 {
        with_world(|world| world.caps)
    }

    fn count(&self, medicine: Medicine) -> u32 {
        with_world(|world| world.medicine[medicine as usize])
    }

    fn level(&self) -> u32 {
        with_world(|world| world.level)
    }

    fn level_share(&self) -> f32 {
        with_world(|world| world.level_share)
    }

    fn perk_points(&self) -> u8 {
        with_world(|world| world.perk_points)
    }

    fn time(&self) -> Time {
        with_world(|world| world.time)
    }

    fn health_gain(&self) -> f32 {
        with_world(|world| world.health_gain)
    }

    fn worn(&self) -> Vec<Thing<'_>> {
        let things = self.own.things(&self.loaded.forms).into_iter();
        things.filter(|thing| thing.worn.contains(Worn::FIRST)).collect()
    }

    fn icon(&self, thing: &Thing<'_>) -> u32 {
        icon_of(thing.object.id())
    }

    fn magic_icon(&self, magic: FormId) -> u32 {
        icon_of(magic)
    }

    fn unarmed_damage(&self) -> f32 {
        let forms = &self.loaded.forms;
        self.judge().damage(&MadeWeapon::new(fists(forms), &Assembly::default(), forms), Some(1.0))
    }

    fn effects(&self) -> Vec<LastingEffect<'_>> {
        let lasting = |effect: MadeEffect| {
            let applied = &effect.source.effects[effect.place];
            let is_addiction = effect.source.cause == Some(Cause::Addiction);
            LastingEffect {
                key: effect.key,
                magic: effect.source.id,
                magic_title: effect.source.title,
                cause: effect.source.cause,
                drug: is_addiction.then_some(effect.drug),
                applied,
                base: &self.loaded.forms.get(applied.effect).unwrap().data,
                is_active: effect.is_active,
                is_instant: effect.casting_source == 3,
                label: label_of(applied.effect.id).to_str().unwrap().into(),
            }
        };
        with_world(|world| world.effects.clone()).into_iter().map(lasting).collect()
    }

    fn ranks(&self, perk: &Form<Perk>) -> Ranks {
        self.ranks.get(&perk.id).cloned().unwrap_or_default()
    }

    fn suits(&self, perk: &Form<Perk>) -> bool {
        suits(perk.id)
    }

    fn is_training(&self, perk: &Form<Perk>) -> bool {
        is_training(perk.id)
    }
}

/// Whether the made-up player has the sex that a perk is for.
pub fn suits(perk: FormId) -> bool {
    !mixed(&[perk.0, 21]).is_multiple_of(5)
}

/// Whether a perk is in the first row of the chart.
pub fn is_training(perk: FormId) -> bool {
    mixed(&[perk.0, 22]).is_multiple_of(4)
}
