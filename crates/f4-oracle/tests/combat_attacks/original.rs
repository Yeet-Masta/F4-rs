//! The game's own machine in its own trees, for somebody in a made-up fight.
//!
//! What the trees do with the world goes through functions of the game. Those of them that are not about attacks are
//! replaced with [`stand_ins`](crate::stand_ins), which ask the [`Scene`] and tell it what is done.

use std::{
    ffi::{CString, c_void},
    sync::{Mutex, MutexGuard, Once, PoisonError},
};

use f4_ai::combat::{
    tree::Priority,
    weapons::{Object, Use},
};
use f4_oracle::game::Game;
use f4_world::time::{Clock, TimeStamp};
use glam::Vec3;

use crate::{
    buffers::{self, Loading, Saving},
    ours::{LEGS, TREES, WALKING},
    scene::{CoverEvent, FIGHTER, FIRST_SLOT, MadeItem, OTHERS, PLAYER, SLOTS, Scene, slot},
    stage::{self, Actor},
    stand_ins,
};

/// Reads what the game has at an offset of something.
pub fn get<T: Copy>(address: usize, offset: usize) -> T {
    // SAFETY: only for objects that the tests have made, or that the game gives to a function.
    unsafe { ((address + offset) as *const T).read_unaligned() }
}

/// Writes there.
pub fn put<T>(address: usize, offset: usize, value: T) {
    // SAFETY: as in `get`.
    unsafe { ((address + offset) as *mut T).write_unaligned(value) };
}

/// Memory for the game that nobody takes back, with so many bytes of 0.
pub fn memory(size: usize) -> usize {
    Vec::leak(vec![0u128; size.div_ceil(16)]).as_ptr().expose_provenance()
}

/// The same for a value.
pub fn keep<T>(value: T) -> usize {
    (&raw const *Box::leak(Box::new(value))).expose_provenance()
}

/// The time of `AITimer`.
pub const TIME: usize = 0x1_45ac_7a08;
/// So many others hold on to something that the game never deletes it.
const MANY: u32 = 1 << 20;
/// Where things of the game have how many others hold on to them.
const HOLDERS: usize = 8;

/// The offsets of a `CombatController`.
pub mod controller {
    pub const SIZE: usize = 0x190;
    pub const GROUP: usize = 0x40;
    pub const STATE: usize = 0x48;
    pub const INVENTORY: usize = 0x50;
    pub const BLACKBOARD: usize = 0x58;
    pub const ATTACKER: usize = 0x68;
    pub const TARGET: usize = 0x6c;
    pub const LAST_TARGET: usize = 0x70;
    pub const CACHED_ATTACKER: usize = 0x178;
    pub const CACHED_TARGET: usize = 0x180;
}

/// The offsets of an aim.
pub mod aim {
    pub const PLACE: usize = 0x18;
    pub const TARGET: usize = 0x24;
    pub const RANK: usize = 0x28;
    pub const CURRENT_RANK: usize = 0x2c;
    pub const PURPOSE: usize = 0x30;
    pub const FLAGS: usize = 0x34;
    pub const TIMER: usize = 0x38;
    /// Only for blows.
    pub const MAX_DISTANCE: usize = 0x40;
    /// Only for blows.
    pub const NEAR: usize = 0x48;
    /// Only for shots, as all that follow.
    pub const SPEED: usize = 0x48;
    pub const DELAY: usize = 0x50;
    pub const TARGET_PLACE: usize = 0x80;
    pub const FLIGHT_TIME: usize = 0xa4;
    pub const FIRE_TIME: usize = 0xa8;
    pub const RANGE: usize = 0xac;
    pub const INACCURACY: usize = 0xb4;
    pub const NODE: usize = 0xb8;
    pub const BLOCKED_AT: usize = 0xc0;
}

/// An aim that the game has made.
#[derive(Clone, Copy)]
pub struct MadeAim {
    pub address: usize,
    pub is_shot: bool,
    pub is_there: bool,
}

/// What the game's functions find, as they get nothing from us.
pub struct Shared {
    pub scene: Scene,
    /// Who is there, by number.
    pub people: Vec<Actor>,
    pub controller: usize,
    pub state: usize,
    pub inventory: usize,
    pub group: usize,
    /// What somebody can have, as `CombatInventoryItem`s, and the forms of these things.
    pub items: Vec<usize>,
    pub forms: Vec<usize>,
    pub projectiles: Vec<usize>,
    pub slots: Vec<usize>,
    /// The `ActorValueInfo` of the limb that each slot needs.
    pub limbs: Vec<usize>,
    /// A `NiPointer<BGSAttackDataMap>`.
    pub attacks: usize,
    /// A `NiPointer<BGSAttackData>` for the attack that somebody makes.
    pub current_attack: usize,
    /// Something that dangers stand for, in the order in which the state has them.
    pub dangers: Vec<usize>,
    pub aims: Vec<MadeAim>,
    /// Ways with their numbers, if they are there.
    pub paths: Vec<(usize, usize)>,
    pub path_count: usize,
    /// The trees by name.
    trees: Vec<(String, usize)>,
    /// A `NiPoint3` of the state.
    pub believed_place: usize,
    /// What the next hit does.
    pub damage: f32,
}

// SAFETY: one test at a time has the game, and all of it runs on that test's thread.
unsafe impl Send for Shared {}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

/// Runs something with what the case has.
pub fn shared<R>(action: impl FnOnce(&mut Shared) -> R) -> R {
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    action(shared.as_mut().expect("a case is going on"))
}

impl Shared {
    /// Who somebody is, by the address that the game has for them.
    pub fn who(&self, address: usize) -> usize {
        let place = self.people.iter().position(|person| person.address() == address);
        place.unwrap_or_else(|| panic!("nobody is at {address:#x}")) + 1
    }

    pub fn address_of(&self, who: usize) -> usize {
        self.people[who - 1].address()
    }

    /// Which item it is. Nothing for no item.
    pub fn item_number(&self, address: usize) -> Option<usize> {
        self.items.iter().position(|item| *item == address)
    }

    pub fn aim_number(&self, address: usize) -> usize {
        self.aims.iter().position(|aim| aim.address == address).expect("an aim of the case") + 1
    }

    pub fn path_number(&self, address: usize) -> usize {
        self.paths.iter().find(|path| path.0 == address).expect("a way of the case").1
    }

    /// Puts the number of somebody where the controller has the target, and who that is.
    pub fn set_target(&mut self, target: usize) {
        self.scene.target = target;
        put(self.controller, controller::TARGET, self.people[target - 1].handle());
        put(self.controller, controller::CACHED_TARGET, self.people[target - 1].address());
    }

    /// Writes what the scene says now to where the game reads it without a function.
    fn renew(&mut self) {
        let Self { scene, .. } = self;
        let at = |moment: TimeStamp| -moment.elapsed(Clock::default());
        let sight = scene.sight();
        let report = sight.report;
        let flags = [
            (0x20, report.is_detected),
            (0x21, report.is_lost),
            (0x22, report.is_known),
            (0x23, report.is_suspected),
            (0x24, report.is_investigated),
            (0x25, report.is_confirmed),
            (0x26, sight.is_in_sight),
            (0x27, sight.is_unobstructed),
            (0x28, sight.is_obstructed),
        ];
        flags.iter().for_each(|&(offset, flag)| put(self.state, offset, flag));
        put(self.state, 0x30, sight.seen_place.to_array());
        put(self.state, 0x48, at(sight.seen_at));
        put(self.state, 0x50, at(sight.obstructed_at));
        put(self.state, 0x58, at(scene.attacked_at()));
        let dangers = scene.dangers();
        put(self.state, 0x90, dangers.len() as u32);

        let ranges = scene.ranges();
        put(self.controller, 0x74, scene.stance_of_fight() as u32);
        put(self.inventory, 0x1bc, ranges.extent);
        put(self.inventory, 0x1c4, ranges.target.min);
        put(self.inventory, 0x1cc, ranges.farthest);

        let targets = scene.targets();
        put(self.group, 0x18, targets.len() as u32);
        put(self.controller, controller::LAST_TARGET, self.people[scene.last_target - 1].handle());

        for (number, person) in self.people.iter_mut().enumerate().map(|(place, person)| (place + 1, person)) {
            person.place(scene.place_of(number));
            person.actor.set(0x130, (scene.strike_state(number) as u32) << 25);
        }
        let fighter = &mut self.people[FIGHTER - 1].actor;
        let weapon_state = scene.number([0.0, 7.99], "weapon state", &[]) as u32;
        fighter.set(0x134, weapon_state << 1 | scene.stance() << 11 | (scene.gun_state() as u32) << 14);
        fighter.set(0x43c, u32::from(scene.yes(5, "is kept", &[])) << 20);
        let minds: bool = scene.yes(60, "race minds", &[]);
        put(fighter.get::<usize>(0x418), 0x1d8, u32::from(!minds) << 19);

        for (number, made) in self.aims.iter().enumerate().filter(|(_, made)| made.is_there && made.is_shot) {
            put(made.address, aim::BLOCKED_AT, at(scene.blocked_at(number + 1)));
        }
        for &(address, number) in &self.paths {
            put(address, 0x14, scene.path_state(number) as u32);
        }
        put(self.believed_place, 0, scene.vector(900.0, "believed", &[]).to_array());
    }
}

/// Everything of a case.
pub struct Original {
    pub game: MutexGuard<'static, Game>,
    controller: usize,
    machine: usize,
}

impl Original {
    pub fn new(mut game: MutexGuard<'static, Game>, scene: Scene) -> Self {
        static PREPARED: Once = Once::new();
        PREPARED.call_once(|| prepare(&mut game));

        let mut people: Vec<_> = (1..=OTHERS.len() as u32 + 1).map(|index| Actor::new(&game, index)).collect();
        stage::set_player(&game, people[PLAYER - 1].address());
        let (controller, state) = (memory(controller::SIZE), memory(0xc0));
        let (inventory, group) = (memory(0x1f8), memory(0x128));
        for person in &mut people {
            stand_ins::give_functions(person);
            person.actor.set(0x328, 0_usize);
        }
        people[FIGHTER - 1].actor.set(0x328, controller);
        people[FIGHTER - 1].actor.set(0x418, memory(0x200));

        construct_source(&game, controller);
        put(controller, controller::GROUP, group);
        put(controller, controller::STATE, state);
        put(controller, controller::INVENTORY, inventory);
        put(controller, controller::BLACKBOARD, memory(0x100));
        put(controller, controller::ATTACKER, people[FIGHTER - 1].handle());
        put(controller, controller::CACHED_ATTACKER, people[FIGHTER - 1].address());
        put(state, 0x18, controller);
        put(inventory, 0, controller);
        put(group, 0x78, memory(0x100));

        let targets = memory(0xd0 * OTHERS.len());
        for (place, other) in OTHERS.iter().enumerate() {
            put(targets, 0xd0 * place, people[other - 1].handle());
        }
        put(group, 0x8, targets);

        let dangers: Vec<_> = (0..4).map(|_| memory(0x40)).collect();
        dangers.iter().for_each(|danger| put(*danger, HOLDERS, MANY));
        put(state, 0x80, Vec::leak(dangers.clone()).as_ptr());

        let limbs: Vec<_> = (0..SLOTS).map(|_| memory(0x10)).collect();
        let slots: Vec<_> = limbs.iter().enumerate().map(|(place, limb)| make_slot(place, *limb)).collect();
        put(slots[2], 0x20, keep([slots[3], slots[4]]));
        put(slots[2], 0x30, 2_u32);
        put(slots[2], 0x38, u32::from(scene.needs_both));
        let projectiles: Vec<_> = scene.items.iter().map(make_projectile).collect();
        let forms: Vec<_> = scene.items.iter().map(make_form).collect();
        let items = scene.items.iter().zip(&forms).map(|(made, form)| make_item(made, *form, &slots)).collect();
        let attacks = make_attacks(&game, &scene, &slots);

        // SAFETY: a number of the game.
        unsafe { *game.global::<f32>(TIME) = scene.seconds };
        let target = scene.target;
        let trees = make_trees(&game);
        let mut shared = Shared {
            scene,
            people,
            controller,
            state,
            inventory,
            group,
            items,
            forms,
            projectiles,
            slots,
            limbs,
            attacks,
            current_attack: memory(8),
            dangers,
            aims: Vec::new(),
            paths: Vec::new(),
            path_count: 0,
            trees,
            believed_place: memory(0x10),
            damage: 0.0,
        };
        shared.set_target(target);
        *SHARED.lock().unwrap_or_else(PoisonError::into_inner) = Some(shared);
        let machine = new_machine(&game, controller);
        Self { game, controller, machine }
    }

    /// Calls a function that takes the machine and something else.
    fn call<T>(&self, address: usize, argument: T) {
        shared(|shared| {
            shared.scene.asked.clear();
            shared.renew();
        });
        // SAFETY: all callers give what the function at the address takes.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize, T)>(address)(self.machine, argument) };
    }

    pub fn start(&self, tree: &str) {
        let root: usize = get(shared(|shared| shared.tree(tree)), 0x10);
        self.call(0x1_410b_f710, root);
    }

    /// Lets the next frame begin, which is as long as both sides' scenes say.
    pub fn set_time(&self, change: impl FnOnce(&mut Scene)) {
        let seconds = shared(|shared| {
            change(&mut shared.scene);
            shared.set_target(shared.scene.target);
            shared.scene.seconds
        });
        // SAFETY: a number of the game.
        unsafe { *self.game.global::<f32>(TIME) = seconds };
    }

    pub fn update(&self) {
        self.call(0x1_410b_f7e0, ());
    }

    pub fn stop(&self) {
        self.call(0x1_410b_fa50, ());
    }

    /// Tells the fighter's machine about an event of the game.
    fn notify(&self, function: usize, event: usize) {
        shared(|shared| {
            shared.scene.asked.clear();
            shared.renew();
        });
        // SAFETY: the signature of `CombatEventSource::Notify`.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize, usize)>(function)(self.controller, event) };
    }

    pub fn tell_animation(&self, event: &str) {
        let made = memory(0x18);
        put(made, 0, shared(|shared| shared.address_of(FIGHTER)));
        put(made, 8, text(&self.game, event));
        put(made, 0x10, text(&self.game, ""));
        self.notify(0x1_40dd_ba30, made);
    }

    /// Something else moves the fighter now: 0 is the AI.
    pub fn tell_motion(&self, [from, to]: [u32; 2]) {
        let made = memory(0x10);
        put(made, 0, shared(|shared| shared.address_of(FIGHTER)));
        put(made, 8, [from, to]);
        self.notify(0x1_40f7_2280, made);
    }

    pub fn tell_cover(&self, event: CoverEvent) {
        let made = memory(0x50);
        let CoverEvent { begins, is_own, is_only_question } = event;
        put(made, 0x18, shared(|shared| shared.address_of(if is_own { FIGHTER } else { OTHERS[3] })));
        put(made, 0x4c, u32::from(begins) << 29 | u32::from(is_only_question) << 31);
        self.notify(0x1_409b_7c40, made);
    }

    pub fn save(&self) -> Vec<u8> {
        let mut buffer = Saving::new();
        self.call(0x1_410c_03c0, &raw mut buffer);
        buffer.written()
    }

    /// Goes on with a new machine from a save.
    pub fn load(&mut self, data: &[u8]) {
        // Who listened to events is gone too.
        construct_source(&self.game, self.controller);
        self.machine = new_machine(&self.game, self.controller);
        // What held on to these things is gone.
        shared(|shared| {
            let aims = shared.aims.iter().filter(|aim| aim.is_there).map(|aim| aim.address);
            aims.chain(shared.paths.iter().map(|path| path.0)).for_each(|address| put(address, HOLDERS, 0_u32));
        });
        let mut buffer = Loading::new(data);
        self.call(0x1_410c_0570, &raw mut buffer);
        assert_eq!(buffer.position as usize, data.len(), "the game leaves something");
    }
}

impl Shared {
    fn tree(&self, name: &str) -> usize {
        let found = self.trees.iter().find(|(other, _)| other.eq_ignore_ascii_case(name));
        found.unwrap_or_else(|| panic!("there is no tree {name}")).1
    }
}

/// Makes the part of a controller that tells others about events, and to which nobody listens yet.
fn construct_source(game: &Game, controller: usize) {
    // SAFETY: the signature of `CombatEventSource`'s constructor, for memory that is large enough.
    unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_408a_7270)(controller) };
}

fn new_machine(game: &Game, controller: usize) -> usize {
    let machine = memory(0x78);
    // SAFETY: the signature of `CombatBehaviorController`'s constructor, for memory that is large enough.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_410b_f5b0)(machine, controller) };
    machine
}

/// Makes a `BSFixedString`.
pub fn text(game: &Game, text: &str) -> usize {
    let (mut made, text) = (0, CString::new(text).unwrap());
    // SAFETY: the signature of its constructor from a text, which the game copies.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut usize, *const i8)>(0x1_41b4_1d40)(&mut made, text.as_ptr());
    };
    made
}

/// The text of a `BSFixedString`.
pub fn read_text(string: usize) -> String {
    // SAFETY: `BSFixedString::QString`, and a text that it gives.
    unsafe {
        let text: unsafe extern "win64" fn(usize) -> *const u8 = std::mem::transmute(0x1_41b4_1fe0_usize);
        f4_oracle::game::text(text(string))
    }
}

/// The game's trees for attacks, and in the place of all others some that only wait.
fn make_trees(game: &Game) -> Vec<(String, usize)> {
    static TREES_MADE: Mutex<Vec<(String, usize)>> = Mutex::new(Vec::new());
    let mut made = TREES_MADE.lock().unwrap_or_else(PoisonError::into_inner);
    if !made.is_empty() {
        return made.clone();
    }

    // SAFETY: the signatures of `CombatBehaviorTreeManager::QInstance` and `InitializeTrees`.
    let manager = unsafe {
        let manager = game.function::<unsafe extern "win64" fn() -> usize>(0x1_408a_95c0)();
        game.function::<unsafe extern "win64" fn(usize)>(0x1_410c_a240)(manager);
        manager
    };
    // The manager has a table with an entry for each tree, of which each has its name, a pointer to the tree and one to
    // the next entry, which is null if the place is free.
    let table: usize = get(manager, 0x28);
    for place in 0..get::<u32>(manager, 0xc) as usize {
        let [_, tree, next]: [usize; 3] = get(table, place * 24);
        if next == 0 {
            continue;
        }
        let name = read_text(tree + 8);
        let is_ours = TREES.iter().any(|ours| ours.eq_ignore_ascii_case(&name));
        let tree = if is_ours { tree } else { make_waiting(game, &name) };
        made.push((name, tree));
    }
    made.extend(WALKING.map(|(name, priority)| (name.to_owned(), make_walking(game, name, priority))));
    made.clone()
}

/// The nodes of the game that made-up trees have.
mod node {
    /// `CombatBehaviorRootNode`.
    pub const ROOT: usize = 0x1_42d6_62d8;
    /// `CombatBehaviorPause`.
    pub const PAUSE: usize = 0x1_42d6_7bc8;
    /// `CombatBehaviorTreeLinkNode`, with the name of a tree.
    pub const LINK: usize = 0x1_42d6_6338;
    /// `CombatBehaviorParallel`.
    pub const PARALLEL: usize = 0x1_42d6_6588;
    /// `CombatBehaviorAcquireResource`, with the name of a resource and a priority.
    pub const CLAIM: usize = 0x1_42d0_cae8;
}

/// Makes a node with what it has of its own.
fn make_node(game: &Game, functions: usize, name: &str, own: [usize; 2], children: Vec<usize>) -> usize {
    let node = memory(0x60);
    // SAFETY: the signature of `CombatBehaviorTreeNode`'s constructor, for memory that is large enough.
    unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_410c_b900)(node) };
    put(node, 0, functions);
    put(node, 8, text(game, name));
    children.iter().for_each(|child| put(*child, 0x10, node));
    put(node, 0x20, children.len() as u32);
    put(node, 0x18, children.leak().as_ptr());
    put(node, 0x28, own);
    node
}

fn make_tree(game: &Game, name: &str, top: usize) -> usize {
    let tree = memory(0x18);
    put(tree, 8, text(game, name));
    put(tree, 0x10, make_node(game, node::ROOT, &format!("Root - {name}"), [0; 2], vec![top]));
    tree
}

fn make_waiting(game: &Game, name: &str) -> usize {
    make_tree(game, name, make_node(game, node::PAUSE, "Wait", [0; 2], Vec::new()))
}

/// Attacks while the legs are in use.
fn make_walking(game: &Game, name: &str, priority: Priority) -> usize {
    let attack = make_node(game, node::LINK, "Attack", [text(game, "Action"), 0], Vec::new());
    let walk = make_node(game, node::PAUSE, "Walk", [0; 2], Vec::new());
    let claim = make_node(game, node::CLAIM, "Use Legs", [text(game, LEGS), priority as usize], vec![walk]);
    make_tree(game, name, make_node(game, node::PARALLEL, "Attack and Walk", [0; 2], vec![attack, claim]))
}

/// Finds a tree by its name, for `CombatController::GetBehaviorTree`.
pub extern "win64" fn find_tree(_: usize, name: usize) -> usize {
    let name = read_text(name);
    shared(|shared| shared.tree(&name))
}

/// Finds the top of a tree by its own name, for `CombatBehaviorTreeManager::FindRootNode`.
pub extern "win64" fn find_root(_: usize, name: usize) -> usize {
    let name = read_text(name);
    let roots: Vec<usize> = shared(|shared| shared.trees.iter().map(|tree| get(tree.1, 0x10)).collect());
    roots.into_iter().find(|root| read_text(root + 8).eq_ignore_ascii_case(&name)).expect("a tree of the case")
}

/// Makes a form with a number and a kind.
fn make_any(size: usize, id: u32, kind: u8) -> usize {
    let form = memory(size);
    put(form, 0, stand_ins::form_functions());
    put(form, 0x14, id);
    put(form, 0x1a, kind);
    form
}

fn make_slot(place: usize, limb: usize) -> usize {
    let made = make_any(0x48, slot(place).id.0, 0x8);
    put(made, 0x40, limb);
    made
}

/// Makes a `BGSProjectile`.
fn make_projectile(made: &MadeItem) -> usize {
    let Some(flight) = made.flight else { return 0 };
    let projectile = make_any(0x400, flight.projectile.unwrap().id.0, 0x3b);
    if let Some(explosion) = made.explosion {
        let form = memory(0x200);
        put(form, 0x124, [explosion.inner_radius, explosion.outer_radius]);
        put(projectile, 0xe8, form);
    }
    stand_ins::set_explodes(projectile, made.explodes());
    projectile
}

/// Where a `TESObjectWEAP` has what an instance of it also has.
const WEAPON_DATA: usize = 0x198;
/// What forms of weapons have as their kind.
const WEAPON: u8 = 0x2b;
const ARMOR: u8 = 0x1d;

fn make_form(made: &MadeItem) -> usize {
    let Object { form, parts } = made.item.object.unwrap();
    let Some(stats) = made.stats else { return make_any(0x400, form.id.0, ARMOR) };
    let weapon = make_any(0x400, form.id.0, WEAPON);
    if parts.is_some() {
        // Nobody may look here: the instance has other numbers.
        for offset in [0x68, 0x98] {
            put(weapon, WEAPON_DATA + offset, 8_usize);
        }
        put(weapon, WEAPON_DATA + 0x110, !0_u32);
        put(weapon, WEAPON_DATA + 0x130, !0_u32);
        put(weapon, WEAPON_DATA + 0xc8, 1000.0_f32);
        put(weapon, WEAPON_DATA + 0xf8, 1000.0_f32);
        // This one is the same for all instances.
        put(weapon, WEAPON_DATA + 0x137, stats.kind.unwrap() as u8);
    } else {
        write_data(weapon + WEAPON_DATA, made);
    }
    weapon
}

/// Writes a `TESObjectWEAP::InstanceData`.
fn write_data(data: usize, made: &MadeItem) {
    let stats = made.stats.unwrap();
    let ranged = memory(0x20);
    put(ranged, 8, made.shot_seconds);
    put(data, 0x98, ranged);
    put(data, 0x68, make_ammo(made));
    put(data, 0xc8, stats.speed);
    put(data, 0xf8, stats.full_power_seconds);
    put(data, 0x110, stats.flags);
    put(data, 0x130, stats.capacity);
    put(data, 0x137, stats.kind.unwrap() as u8);
}

fn make_ammo(made: &MadeItem) -> usize {
    match made.item.ammo() {
        Some(ammo) => make_any(0x200, ammo.id.0, 0x2c),
        None => 0,
    }
}

/// Makes a `CombatInventoryItem`.
fn make_item(made: &MadeItem, form: usize, slots: &[usize]) -> usize {
    let (item, object) = (memory(0x60), made.item.object.unwrap());
    put(item, 0, stand_ins::item_functions());
    put(item, HOLDERS, MANY);
    put(item, 0x10, form);
    if let Some(parts) = object.parts {
        let data = memory(0x180);
        put(data, HOLDERS, MANY);
        if made.stats.is_some() {
            write_data(data, made);
        }
        // Nobody reads here. It is for us, to know the instance again.
        put(data, 0x170, parts);
        put(item, 0x18, data);
    }
    let role = made.item.roles[0].unwrap();
    put(item, 0x24, (role as u32) << 8);
    put(item, 0x28, slots[(made.item.place.slot.unwrap().id.0 - FIRST_SLOT) as usize]);
    if let Use::Far(_) = made.item.usage {
        put(item, 0x38, make_ammo(made));
    }
    item
}

/// What a `BGSObjectInstance` is.
pub fn object_at(instance: usize) -> Option<Object> {
    let [form, data]: [usize; 2] = get(instance, 0);
    (form != 0).then(|| Object {
        form: f4_forms::Link::new(f4_forms::FormId(get(form, 0x14))),
        parts: (data != 0).then(|| get(data, 0x170)),
    })
}

/// Makes a `BGSAttackDataMap` and a pointer to it.
fn make_attacks(game: &Game, scene: &Scene, slots: &[usize]) -> usize {
    let entries = memory(24 * (scene.attacks.len() + 1));
    for (place, (event, attack)) in scene.attacks.iter().enumerate() {
        let data = memory(0x60);
        put(data, HOLDERS, MANY);
        put(data, 0x10, text(game, event));
        put(data, 0x1c, attack.chance);
        put(data, 0x28, attack.flags);
        put(data, 0x2c, [attack.attack_angle, attack.strike_angle]);
        put(data, 0x44, attack.recovery_seconds);
        let slot = |slot: Option<f4_forms::Link<_>>| match slot {
            Some(slot) => slots[(slot.id.0 - FIRST_SLOT) as usize],
            None => 0,
        };
        put(data, 0x50, [slot(attack.weapon_slot), slot(attack.required_slot)]);
        // Any pointer says that the place is taken.
        put(entries, 24 * place, [text(game, event), data, 8]);
    }
    let map = memory(0x48);
    put(map, HOLDERS, MANY);
    put(map, 0x1c, scene.attacks.len() as u32);
    put(map, 0x38, entries);
    keep([map])
}

/// What an aim of the game is now, as numbers.
pub fn aim_numbers(number: usize) -> Option<(Vec<u32>, Vec<f32>)> {
    let made = shared(|shared| shared.aims[number - 1]);
    made.is_there.then(|| {
        let at = made.address;
        let target = get::<u32>(at, aim::TARGET);
        let mut whole = vec![target, get(at, aim::RANK), get(at, aim::CURRENT_RANK), get(at, aim::PURPOSE)];
        whole.push(get(at, aim::FLAGS));
        let mut numbers = get::<[f32; 3]>(at, aim::PLACE).to_vec();
        if made.is_shot {
            whole.push((get::<usize>(at, aim::NODE) != 0).into());
            numbers.extend(get::<[f32; 3]>(at, aim::TARGET_PLACE));
            numbers.extend(get::<[f32; 2]>(at, aim::RANGE));
            let others = [aim::SPEED, aim::DELAY, aim::FLIGHT_TIME, aim::FIRE_TIME, aim::INACCURACY];
            numbers.extend(others.map(|offset| get::<f32>(at, offset)));
        } else {
            numbers.extend([aim::NEAR, aim::MAX_DISTANCE].map(|offset| get::<f32>(at, offset)));
        }
        (whole, numbers)
    })
}

/// A `NiPoint3`.
pub fn vector(address: usize) -> Vec3 {
    Vec3::from_array(get(address, 0))
}

/// Gives the game our functions, for as long as the process runs.
fn prepare(game: &mut Game) {
    /// Where the game has the address of `type_info::name`, of the C++ library.
    const NAME: usize = 0x1_42c1_7ef0;
    /// Texts that the game makes when it starts. That is not done here, as it makes much more then.
    const TEXTS: [(usize, &str); 4] = [
        (0x1_458d_53d0, "ReloadComplete"),
        (0x1_458d_5148, "arrowRelease"),
        (0x1_458d_53b0, "WeaponFire"),
        (0x1_458d_50a8, "HitFrame"),
    ];

    /// Any name does, as long as no two classes have the same: the game only compares them.
    extern "win64" fn name(class: usize) -> usize {
        class + 0x10
    }

    buffers::prepare(game);
    // SAFETY: a place for the address of a function with this signature, and places for texts.
    unsafe {
        *game.global::<extern "win64" fn(usize) -> usize>(NAME) = name;
        for (place, name) in TEXTS {
            *game.global::<usize>(place) = text(game, name);
        }
    }
    let functions = [(0x1_408a_2410, find_tree as *const c_void), (0x1_410c_a1b0, find_root as *const c_void)];
    for (address, function) in functions.into_iter().chain(stand_ins::all()) {
        // SAFETY: all of them have the signatures of what they replace.
        unsafe { game.replace(address, function) };
    }
}
