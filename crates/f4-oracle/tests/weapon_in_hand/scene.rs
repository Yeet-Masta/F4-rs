//! What both sides see of the world, and what they wrote down. Somebody of the game with weapons in their hands.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_ai::{
    combat::attacks::EquipIndex,
    life::{Gun, Posture, Stance, Weapon as Out},
};
use f4_core::random::Random;
use f4_forms::{
    Form, FormId, Link,
    equipment::{Weapon, WeaponStats},
    sound::Sound,
};
use f4_gameplay::armed::{Action, Deed, Others};
use f4_oracle::game::Game;

use super::{
    forms::Loaded,
    stage::{self, Actor, Object},
};

/// One thing that happened, in either.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Note {
    Did(Deed),
    Began(Action),
}

/// What an action does as it begins.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beginning {
    pub begins: bool,
    /// What the animation makes of the weapon at once.
    pub weapon: Option<Out>,
    pub unequips: bool,
}

/// What others answer, and what they were told.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// What the next actions do, in turn.
    pub beginnings: Vec<Beginning>,
    next: usize,
    pub notes: Vec<Note>,
}

thread_local! {
    /// What the stand-ins for the game's functions see.
    static SCENE: RefCell<Scene> = RefCell::new(Scene::default());
    /// The action that is about to begin.
    static ACTION: Cell<usize> = const { Cell::new(0) };
    /// What the graph has as `iSyncWeaponDrawState`.
    static DRAWS: Cell<i32> = const { Cell::new(0) };
    /// The data of the weapons in the hands, by where they are held.
    static HELD: RefCell<Vec<(usize, EquipIndex)>> = const { RefCell::new(Vec::new()) };
}

impl Scene {
    pub fn random(random: &mut Random) -> Self {
        let beginning = |_| Beginning {
            begins: !chance(random, 3),
            weapon: chance(random, 4).then(|| out(random)),
            unequips: !chance(random, 4),
        };
        Self { beginnings: (0..8).map(beginning).collect(), ..Self::default() }
    }

    fn begin(&mut self, action: Action) -> Beginning {
        self.notes.push(Note::Began(action));
        let beginning = self.beginnings[self.next % self.beginnings.len()];
        self.next += 1;
        beginning
    }
}

impl Others for Scene {
    fn act(&mut self, deed: Deed) {
        self.notes.push(Note::Did(deed));
    }

    fn animate(&mut self, action: Action, posture: &mut Posture) -> bool {
        let Beginning { begins, weapon, .. } = self.begin(action);
        if let Some(weapon) = weapon {
            posture.weapon = weapon;
        }
        begins
    }

    fn is_unequipping(&self) -> bool {
        self.beginnings[(self.next - 1) % self.beginnings.len()].unequips
    }
}

pub fn chance(random: &mut Random, one_in: u32) -> bool {
    random.below(one_in) == 0
}

pub fn pick<T: Copy>(from: &[T], random: &mut Random) -> T {
    from[random.below(from.len() as u32) as usize]
}

fn out(random: &mut Random) -> Out {
    Out::from_number(random.below(6) as u8)
}

/// A stance, a state of the weapon and what somebody does with a gun.
pub fn posture(random: &mut Random) -> Posture {
    Posture {
        weapon: out(random),
        gun: Gun::from_number(random.below(9) as u8),
        stance: Stance::from_number(random.below(6) as u8),
        ..Posture::default()
    }
}

/// Lets the game do something, and gives what it wrote down.
pub fn played(scene: &Scene, action: impl FnOnce()) -> Vec<Note> {
    SCENE.set(scene.clone());
    action();
    SCENE.take().notes
}

/// Writes down what the game did.
pub fn did(deed: Deed) {
    SCENE.with_borrow_mut(|scene| scene.act(deed));
}

/// Takes back what was written down last.
pub fn forget_last() {
    SCENE.with_borrow_mut(|scene| scene.notes.pop());
}

/// How much was written down so far.
pub fn noted() -> usize {
    SCENE.with_borrow(|scene| scene.notes.len())
}

/// An object full of zeros that stays as long as the program.
pub fn leaked(size: usize) -> usize {
    let object = Object::new(size);
    let address = object.address();
    std::mem::forget(object);
    address
}

/// Where the game has the numbers of a posture.
mod place {
    pub const STATE: usize = 0x128;
    pub const POSTURE: usize = 0x134;
}
const WEAPON_SHIFT: u32 = 1;
const STANCE_SHIFT: u32 = 11;
const GUN_SHIFT: u32 = 14;

/// The size of what the game has for each thing in a hand.
const ITEM: usize = 0x28;
/// Where a weapon has what its parts change, and how much that is.
const OWN_DATA: usize = 0x198;
const DATA_SIZE: usize = 0x140;
/// Where that has its flags, its capacity and how long it is charged.
const FLAGS: usize = 0x110;
const AMMO: usize = 0x68;
const CAPACITY: usize = 0x130;
const FULL_POWER: usize = 0xf8;
/// The sound that it makes while nothing happens.
const HUM: usize = 0x30;

/// A weapon in somebody's hand.
pub struct Held {
    pub form: &'static Form<Weapon>,
    /// What it can do with its parts, which are made up.
    pub stats: WeaponStats,
    pub index: EquipIndex,
    /// The sound that it makes while nothing happens.
    pub hum: Option<Link<Sound>>,
    /// What the game keeps of it while it is held.
    pub data: Object,
    instance: Object,
}

/// Somebody of the game with weapons.
pub struct Person {
    pub body: Actor,
    pub held: Vec<Held>,
    items: Object,
    pub state_functions: Box<[*const c_void; 64]>,
}

extern "win64" fn nothing() -> usize {
    0
}

impl Held {
    /// One of the owner's weapons, with other flags and sizes now and then.
    pub fn random(loaded: &'static Loaded, place: usize, random: &mut Random) -> Self {
        let count = loaded.forms.weapons.len() as u32;
        let form = loaded.forms.weapons.iter().nth(random.below(count) as usize).unwrap();
        let mut stats = form.data.stats;
        let mut instance = Object::new(DATA_SIZE);
        for offset in (0..DATA_SIZE).step_by(8) {
            instance.set(offset, at::<u64>(loaded.address(form.id) + OWN_DATA + offset));
        }
        // So many hold on to it that the game never frees it.
        instance.set(8, 1_000_000_u32);
        for bit in [1, 3, 9, 11, 15, 20, 21, 22, 24] {
            if chance(random, 4) {
                stats.flags ^= 1 << bit;
            }
        }
        if chance(random, 3) {
            stats.capacity = pick(&[0, 1, 2, 10, 300], random);
        }
        if chance(random, 3) {
            stats.full_power_seconds = pick(&[0.0, 0.5, 2.0], random);
        }
        instance.set(FLAGS, stats.flags);
        instance.set(CAPACITY, stats.capacity);
        instance.set(FULL_POWER, stats.full_power_seconds);
        let hum = chance(random, 2).then(|| Link::new(FormId(0x1000 + place as u32)));
        instance.set(HUM, hum.map_or(0, |sound| sound.id.0 as usize));
        let mut data = Object::new(0xa8);
        data.set(8, 1_000_000_u32);
        Self { form, stats, index: EquipIndex(place as u32), hum, data, instance }
    }

    /// What it shoots, for the game.
    pub fn set_ammo(&mut self, address: usize) {
        self.instance.set(AMMO, address);
    }

    /// The form and what its parts change, as the game hands it on.
    pub fn instance(&self, loaded: &Loaded) -> [usize; 2] {
        [loaded.address(self.form.id), self.instance.address()]
    }
}

/// Reads what the game has at an address.
pub fn at<T: Copy>(address: usize) -> T {
    // SAFETY: the tests only ask for numbers and addresses in objects that are there.
    unsafe { (address as *const T).read_unaligned() }
}

impl Person {
    pub fn new(loaded: &'static Loaded, game: &Game, weapons: usize, random: &mut Random) -> Self {
        /// Where the part for those who are near has what is held, and how many things there are.
        const ITEMS: usize = 0x288;
        const COUNT: usize = 0x298;

        let mut body = Actor::new(game, 1);
        body.functions.fill(nothing as *const c_void);
        let held: Vec<_> = (0..weapons).map(|place| Held::random(loaded, place, random)).collect();
        let mut items = Object::new(ITEM * weapons.max(1));
        for (place, held) in held.iter().enumerate() {
            let [form, instance] = held.instance(loaded);
            items.set(place * ITEM, [form, instance]);
            items.set(place * ITEM + 0x18, held.index.0);
            items.set(place * ITEM + 0x20, held.data.address());
        }
        HELD.set(held.iter().map(|held| (held.data.address(), held.index)).collect());
        body.middle_high.set(ITEMS, items.address());
        body.middle_high.set(COUNT, weapons as u32);
        let mut state_functions = Box::new([nothing as *const c_void; 64]);
        state_functions[0x108 / 8] = 0x1_40e1_5820_usize as *const c_void;
        state_functions[0x110 / 8] = 0x1_40e2_2e40_usize as *const c_void;
        body.functions[0x648 / 8] = 0x1_40d7_4260_usize as *const c_void;
        body.functions[0x508 / 8] = model as *const c_void;
        body.functions[0x778 / 8] = load as *const c_void;
        body.actor.set(place::STATE, state_functions.as_ptr());
        stage::set_player(game, 0);
        Self { body, held, items, state_functions }
    }

    /// Makes them the player.
    pub fn become_player(&mut self, game: &Game) {
        stage::set_player(game, self.body.address());
        self.state_functions[0x108 / 8] = 0x1_40eb_f3f0_usize as *const c_void;
        self.state_functions[0x110 / 8] = 0x1_40eb_5c00_usize as *const c_void;
        self.body.functions[0x648 / 8] = 0x1_40ef_b9d0_usize as *const c_void;
    }

    pub fn set_posture(&mut self, posture: &Posture) {
        let bits = (posture.weapon as u32) << WEAPON_SHIFT
            | (posture.stance as u32) << STANCE_SHIFT
            | (posture.gun as u32) << GUN_SHIFT;
        self.body.actor.set(place::POSTURE, bits);
    }

    pub fn posture(&self) -> Posture {
        let bits: u32 = self.body.actor.get(place::POSTURE);
        Posture {
            weapon: Out::from_number((bits >> WEAPON_SHIFT & 7) as u8),
            stance: Stance::from_number((bits >> STANCE_SHIFT & 7) as u8),
            gun: Gun::from_number((bits >> GUN_SHIFT & 0xf) as u8),
            ..Posture::default()
        }
    }

    /// Where the game has one of the weapons in the hands, as it hands it on.
    pub fn item(&self, place: usize) -> usize {
        self.items.address() + place * ITEM
    }
}

/// The model that others see. There is none for the player's own eyes, so that everything is shown once.
pub extern "win64" fn model(_actor: usize, is_for_own_eyes: bool) -> *const usize {
    static MODEL: std::sync::LazyLock<[usize; 2]> = std::sync::LazyLock::new(|| {
        let mut model = Object::new(0x1000);
        model.set(0, 1_000_000_u32);
        let address = model.address();
        // It stays as long as the program.
        std::mem::forget(model);
        [address, 0]
    });
    &raw const MODEL[usize::from(is_for_own_eyes)]
}

extern "win64" fn load(_actor: usize, _weapon: usize, index: u32) -> bool {
    did(Deed::Load(EquipIndex(index)));
    true
}

/// The index of a weapon by what the game keeps of it.
fn index_of(data: usize) -> EquipIndex {
    HELD.with_borrow(|held| held.iter().find(|(address, _)| *address == data).expect("a weapon that is held").1)
}

/// The numbers of default actions begin here, as the game gets them in place of addresses.
const ACTIONS: usize = 0xac00;

/// An action by its place among the default objects.
pub fn action(number: u32) -> Action {
    match number {
        37 => Action::Strike,
        56 => Action::Draw,
        57 => Action::PutAway,
        72 => Action::HoldAtOnce,
        108 => Action::Reload,
        109 => Action::PullBolt,
        113 => Action::FireOnce,
        114 => Action::FireCharged,
        115 => Action::FireWhileHeld,
        116 => Action::FireAutomatic,
        other => panic_in_game(&format!("default object {other} is no action that is known here")),
    }
}

/// A panic cannot pass through the game's code.
fn panic_in_game(reason: &str) -> ! {
    eprintln!("{reason}");
    std::process::abort()
}

/// Begins an action that the game names by its number. What the animation makes of the weapon is left out.
pub fn begins(action: Action) -> bool {
    SCENE.with_borrow_mut(|scene| scene.begin(action)).begins
}

fn begin(number: usize, actor: usize) -> Beginning {
    let action = action((number - ACTIONS) as u32);
    if action == Action::Draw && DRAWS.get() != 1 {
        panic_in_game("the graph does not know that the weapon is drawn");
    }
    let beginning = SCENE.with_borrow_mut(|scene| scene.begin(action));
    if let Some(weapon) = beginning.weapon {
        let bits: u32 = at(actor + place::POSTURE);
        let bits = bits & !(7 << WEAPON_SHIFT) | (weapon as u32) << WEAPON_SHIFT;
        // SAFETY: the actor has its state there.
        unsafe { ((actor + place::POSTURE) as *mut u32).write(bits) };
    }
    beginning
}

/// The name that the game compares with the event of an action.
const UNEQUIP: usize = 0x1_458d_4f40;
/// `iSyncWeaponDrawState`.
const DRAW_STATE: usize = 0x1_458d_5388;

macro_rules! stand_ins {
    ($($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        /// Functions of the game that belong to others, and what stands for them here.
        pub const STAND_INS: &[(usize, *const c_void)] = &[$(($address, $name as *const c_void)),*];
    };
}

stand_ins! {
    // Actions, and the names in them, which are only compared.
    0x1_4006_b2a0 default_objects() -> *const usize {
        const FIRST: usize = 0x20 / 8;
        static OBJECTS: [usize; 200] = {
            let mut objects = [0; 200];
            let mut number = FIRST;
            while number < 200 {
                objects[number] = ACTIONS + number - FIRST;
                number += 1;
            }
            objects
        };
        OBJECTS.as_ptr()
    }
    0x1_4016_a990 begin_action(to: usize, _priority: u32, actor: usize, action: usize, _target: usize) -> usize {
        // SAFETY: `ActionInput` has the actor at its second place.
        unsafe { ((to + 8) as *mut usize).write(actor) };
        ACTION.set(action);
        to
    }
    0x1_4016_a880 end_action(_data: usize) {}
    0x1_41b4_1ca0 no_name(name: &mut usize) -> usize { *name = 0; 0 }
    0x1_41b4_1e60 forget_name(_name: usize) {}
    0x1_40f1_e880 do_action(data: usize) -> bool {
        const EVENT: usize = 0x28;
        let beginning = begin(ACTION.get(), at(data + 8));
        if beginning.unequips {
            // SAFETY: the name of the event is there.
            unsafe { ((data + EVENT) as *mut usize).write(at(UNEQUIP)) };
        }
        beginning.begins
    }
    0x1_40e0_4fb0 perform(actor: usize, action: usize, _target: usize) -> bool { begin(action, actor).begins }
    0x1_4081_d3f0 set_graph_number(_graph: usize, name: usize, value: i32) -> bool {
        if name == DRAW_STATE { DRAWS.set(value) } else { did(Deed::SetMagicReady(value != 0)) }
        true
    }

    // Drawing.
    0x1_40db_7dd0 update_movement_type(_actor: usize) { did(Deed::UpdateMovementType); }
    0x1_40ae_2110 tell_weapon_state() { did(Deed::TellWeaponState); }
    0x1_40eb_2e10 yield_up(_player: usize, is_yielding: bool) { did(Deed::Yield(is_yielding)); }
    0x1_40e8_7780 hide_bones(actor: usize, hides: bool) -> bool {
        // Nobody knows what those hold who are far away, so that the original does nothing here.
        let is_near = at::<usize>(at::<usize>(actor + stage::offset::PROCESS) + 8) != 0;
        if is_near {
            did(Deed::ShowWeapons(!hides));
        }
        is_near
    }
    0x1_40d5_b120 hang(_queue: usize, _actor: usize, _weapon: usize, index: u32, is_out: bool) {
        did(Deed::HangWeapon { index: EquipIndex(index), is_out });
    }
    0x1_40e7_9aa0 tell_inventory(_process: usize, event: &[u32; 2]) {
        did(Deed::TellDrawn { index: EquipIndex(event[1]), is_out: event[0] == 1 });
    }
    0x1_40d6_df70 start_hum(_actor: usize, index: u32, sound: usize) {
        did(Deed::StartHum { index: EquipIndex(index), sound: Link::new(FormId(sound as u32)) });
    }
    0x1_40e6_f680 end_hum(data: usize, _at_once: bool) { did(Deed::EndHum(index_of(data))); }
    0x1_40e3_9030 end_command(_process: usize, _: bool) { did(Deed::EndCommand); }
    0x1_40e9_9ac0 show_shield(_player: usize) { did(Deed::ShowShield); }
    0x1_40eb_0f60 light_torch(_player: usize) { did(Deed::LightTorch); }
    0x1_4124_d4f0 tell_camera(_camera: usize, is_out: bool) { did(Deed::TellCamera { is_out }); }
    0x1_40d5_c6e0 show_magic(_queue: usize, _actor: usize, hand: u32, is_out: bool, _: bool) {
        did(Deed::ShowMagic { hand: hand as u8, is_out });
    }
    0x1_40c6_3910 interrupt_spell(caster: usize, _: bool) { did(Deed::InterruptSpell { hand: caster as u8 }); }
    0x1_401a_c9e0 forget_weight(_inventory: usize) { did(Deed::ForgetWeight); }
    0x1_4002_4370 rides(_actor: usize) -> bool { false }
    0x1_40e0_f130 mount(_actor: usize, to: &mut u32) -> *const u32 { *to = 0; to }

    0x1_401c_19b0 show_power(_body: usize, _part: u32, _name: usize, power: f32) {
        did(Deed::ShowPower { index: EquipIndex((power / power_at(0)) as u32 - 1), power });
    }

    // How strong a weapon is, which is a number by its place here.
    0x1_4066_17f0 charge(item: usize, _actor: usize, _before: bool) -> f32 { power_at(at(item + 0x18)) }
}

/// How strong the weapon is that is held somewhere.
pub fn power_at(index: u32) -> f32 {
    0.25 * (index + 1) as f32
}
