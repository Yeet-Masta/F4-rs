//! What the player can choose in the menu, and what they plan there.

use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
};

use f4_ai::values::Action;
use f4_core::random::Random;
use f4_forms::{
    actor_value::ActorValueKind,
    body::BodyParts,
    equipment::{Weapon, WeaponKind},
};
use f4_gameplay::vats::{
    chance::strikes,
    plan::{Arm, Arsenal, Boosts, Plan, PlanSettings, Step, Wish, health_left, places},
    targets::{Candidate, Chooser, Somebody, Target, TargetSettings, Targets, View, limbs_for_blows, next_part},
};
use f4_oracle::{
    game::Game,
    records::GameForm,
    shading::{Memory, nothing},
};
use glam::{EulerRot, Mat3, Vec3};

use super::{
    functions, kept,
    layout::command,
    original::state_of,
    owned::owned,
    perks::{self, ASK_PERKS, Perks},
    prepared, set_player, with_all,
    world::{action_number, key, person},
};

/// How many targets there are.
const COUNT: usize = 8;

/// What the stand-ins know.
#[derive(Clone, Debug, Default)]
struct Facts {
    people: Vec<usize>,
    is_hostile: Vec<bool>,
    chosen: Option<u32>,
    body: usize,
    is_restricted: bool,
    lost: u32,
    /// Of how many nodes of a model one is missing.
    missing: u32,
    lit: Vec<(usize, u8)>,
    weapon: usize,
    ammo: usize,
    total: u32,
    loaded: u32,
    cost: f32,
    reload_cost: f32,
    action_points: f32,
    heading: f32,
    is_ghost: bool,
    fade: u32,
    refraction: usize,
    /// Each command whose damage the game asked for: its factor, and whether it is critical.
    foreseen: Vec<(u32, bool)>,
    health: [f32; 2],
    shown: f32,
}

thread_local! {
    static FACTS: RefCell<Facts> = RefCell::default();
}

fn facts<R>(action: impl FnOnce(&mut Facts) -> R) -> R {
    FACTS.with_borrow_mut(action)
}

/// A number for a name, so that some nodes are missing.
fn hash(name: &str) -> u32 {
    name.bytes().fold(7, |hash, byte| hash.wrapping_mul(31).wrapping_add(byte.to_ascii_lowercase().into()))
}

fn has_node(name: &str) -> bool {
    hash(name) % 7 != facts(|facts| facts.missing)
}

mod stand_ins {
    use super::*;

    pub extern "win64" fn resolve(handle: &u32, out: &mut usize) -> bool {
        *out = if *handle == 0 { 0 } else { facts(|facts| facts.people[*handle as usize - 1]) };
        *out != 0
    }
    pub extern "win64" fn handle(person: usize, out: &mut u32) -> *const u32 {
        *out = facts(|facts| facts.people.iter().position(|&other| other == person)).unwrap() as u32 + 1;
        out
    }
    pub extern "win64" fn heading(_: usize) -> f32 {
        facts(|facts| facts.heading)
    }
    pub extern "win64" fn is_hostile(person: usize, _: usize) -> bool {
        facts(|facts| {
            let who = facts.people.iter().position(|&other| other == person).unwrap();
            facts.is_hostile[who]
        })
    }
    pub extern "win64" fn choose(_: usize, place: u32) {
        facts(|facts| facts.chosen = Some(place));
    }
    pub extern "win64" fn body(_: usize) -> usize {
        facts(|facts| facts.body)
    }
    pub extern "win64" fn has_keyword(_: usize, _: usize, _: usize) -> bool {
        facts(|facts| facts.is_restricted)
    }
    pub extern "win64" fn is_lost(_: usize, limb: u8) -> bool {
        facts(|facts| facts.lost >> limb & 1 != 0)
    }
    pub unsafe extern "win64" fn node(_: usize, name: &usize, _: bool, _: bool) -> usize {
        /// Where the game's list of texts has a text, and the one that is the same except for large letters.
        const TEXT: usize = 0x18;
        const SAME: usize = 0x10;
        const IS_SAME: u32 = 1 << 14;
        thread_local!(static NODE: RefCell<&'static mut Memory> = RefCell::new(kept()));
        // SAFETY: the game gives one of its texts.
        let name = unsafe {
            let is_same = *((*name + 8) as *const u32) & IS_SAME != 0;
            let entry = if is_same { *((*name + SAME) as *const usize) } else { *name };
            CStr::from_ptr((entry + TEXT) as *const c_char).to_str().unwrap()
        };
        NODE.with_borrow_mut(|node| {
            node.set(8, 1_000_000u32);
            if has_node(name) { node.address() } else { 0 }
        })
    }
    pub extern "win64" fn light(effect: usize, segment: u8) {
        facts(|facts| facts.lit.push((effect, segment)));
    }
    pub extern "win64" fn same(this: usize) -> usize {
        this
    }
    pub extern "win64" fn instance(out: &mut [usize; 2], form: usize, _: usize) -> *const [usize; 2] {
        *out = [form, 0];
        out
    }

    pub extern "win64" fn weapon(_: usize, out: &mut [usize; 2], _: u32) -> *const [usize; 2] {
        *out = [facts(|facts| facts.weapon), 0];
        out
    }
    pub extern "win64" fn ammo(_: usize, _: u32) -> usize {
        facts(|facts| facts.ammo)
    }
    pub extern "win64" fn total(_: usize, _: usize) -> u32 {
        facts(|facts| facts.total)
    }
    pub extern "win64" fn loaded(_: usize, _: u32) -> u32 {
        facts(|facts| facts.loaded)
    }
    pub extern "win64" fn cost() -> f32 {
        facts(|facts| facts.cost)
    }
    pub extern "win64" fn reload_cost() -> f32 {
        facts(|facts| facts.reload_cost)
    }
    pub extern "win64" fn action_points(_: usize, _: usize) -> f32 {
        facts(|facts| facts.action_points)
    }
    pub extern "win64" fn actor_values() -> usize {
        static VALUES: [usize; 0x200] = [0; 0x200];
        VALUES.as_ptr().addr()
    }

    pub extern "win64" fn foresee(pointer: &usize) -> f32 {
        const IS_CRITICAL: u8 = 2;
        let memory = GameForm { address: *pointer };
        // SAFETY: a command has both.
        let (factor, state) = unsafe { (memory.get::<u32>(command::DAMAGE), memory.get::<u8>(command::STATE + 1)) };
        facts(|facts| facts.foreseen.push((factor, state & IS_CRITICAL != 0)));
        // The game has one command for all of these, and never takes this back. It only changes what the menu shows.
        // SAFETY: as above.
        unsafe { ((*pointer + command::STATE + 1) as *mut u8).write(state & !IS_CRITICAL) };
        DAMAGE
    }
    pub extern "win64" fn health(_: usize, _: usize) -> f32 {
        facts(|facts| facts.health[0])
    }
    pub extern "win64" fn full_health(_: usize, _: usize) -> f32 {
        facts(|facts| facts.health[1])
    }
    pub extern "win64" fn show_health(_: usize, percent: &f32) {
        facts(|facts| facts.shown = *percent);
    }

    pub extern "win64" fn yes() -> bool {
        true
    }

    pub extern "win64" fn is_child(_: usize) -> bool {
        false
    }
    pub extern "win64" fn is_ghost(_: usize) -> bool {
        facts(|facts| facts.is_ghost)
    }
    pub extern "win64" fn fade(_: usize) -> u32 {
        facts(|facts| facts.fade)
    }
    pub extern "win64" fn refraction(_: usize) -> usize {
        facts(|facts| facts.refraction)
    }
}

const REPLACED: [(usize, *const c_void); 46] = [
    ASK_PERKS,
    (0x1_4000_ab60, stand_ins::resolve as *const c_void),
    (0x1_4000_ac90, stand_ins::resolve as *const c_void),
    (0x1_4002_3870, stand_ins::resolve as *const c_void),
    (0x1_4041_1410, stand_ins::handle as *const c_void),
    (0x1_40d8_9690, stand_ins::handle as *const c_void),
    (0x1_40d9_1080, stand_ins::is_hostile as *const c_void),
    (0x1_40bd_78c0, nothing as *const c_void),
    (0x1_40bd_acb0, stand_ins::choose as *const c_void),
    (0x1_40d6_fdc0, stand_ins::body as *const c_void),
    (0x1_4040_99d0, stand_ins::is_lost as *const c_void),
    (0x1_41c9_3980, stand_ins::node as *const c_void),
    (0x1_4054_f280, stand_ins::light as *const c_void),
    (0x1_401e_7d70, stand_ins::same as *const c_void),
    (0x1_401e_7f40, nothing as *const c_void),
    (0x1_401e_7e60, nothing as *const c_void),
    (0x1_420f_0b10, nothing as *const c_void),
    (0x1_420c_74f0, nothing as *const c_void),
    (0x1_420b_9c80, nothing as *const c_void),
    (0x1_40df_fdd0, nothing as *const c_void),
    (0x1_40df_fd00, stand_ins::weapon as *const c_void),
    (0x1_40db_4ea0, stand_ins::ammo as *const c_void),
    (0x1_4030_d110, stand_ins::total as *const c_void),
    (0x1_40d8_ea40, stand_ins::loaded as *const c_void),
    (0x1_4069_92c0, stand_ins::cost as *const c_void),
    (0x1_4069_9290, stand_ins::reload_cost as *const c_void),
    (0x1_4006_b1f0, stand_ins::actor_values as *const c_void),
    (0x1_40ae_1e90, nothing as *const c_void),
    (0x1_40ae_21d0, nothing as *const c_void),
    (0x1_412b_e320, nothing as *const c_void),
    (0x1_40bd_d3e0, nothing as *const c_void),
    (0x1_402f_7b50, stand_ins::instance as *const c_void),
    (0x1_41b1_11f0, nothing as *const c_void),
    (0x1_40fe_3f00, nothing as *const c_void),
    (0x1_40fe_2070, nothing as *const c_void),
    (0x1_40fb_e050, nothing as *const c_void),
    (0x1_40fb_df70, nothing as *const c_void),
    (0x1_40fb_fd40, nothing as *const c_void),
    (0x1_40fb_def0, nothing as *const c_void),
    (0x1_4204_cb90, nothing as *const c_void),
    (0x1_4204_c870, nothing as *const c_void),
    (0x1_40d7_3f50, stand_ins::is_ghost as *const c_void),
    (0x1_40e4_4ad0, stand_ins::fade as *const c_void),
    (0x1_4008_abc0, stand_ins::refraction as *const c_void),
    (0x1_40d7_04e0, player_position as *const c_void),
    (0x1_40df_7770, nothing as *const c_void),
];

extern "win64" fn player_position(player: usize) -> usize {
    player + POSITION
}

const POSITION: usize = 0xd0;

/// Where the menu has what.
mod object {
    /// The targets, how many, and their order from left to right.
    pub const TARGETS: usize = 0x220;
    pub const TARGET_COUNT: usize = 0x230;
    pub const ORDER: usize = 0x238;
    pub const ORDER_COUNT: usize = 0x248;
    /// The kinds of parts that count.
    pub const KINDS: usize = 0x250;
    /// The parts of the target.
    pub const PARTS: usize = 0x310;
    pub const PART_COUNT: usize = 0x698;
    pub const SIZE_OF_PART: usize = 0x38;
    /// What is planned.
    pub const PLAN: usize = 0x6a0;
    pub const GROUP_COUNT: usize = 0x1228;
    pub const SIZE_OF_GROUP: usize = 0xb8;
    /// The chosen target and part.
    pub const TARGET: usize = 0x1230;
    pub const PART: usize = 0x1234;
    /// Whether the player strikes.
    pub const STRIKES: usize = 0x15cf;
}

/// The menu of the game, as far as it is about choosing.
struct Menu<'g> {
    game: &'g Game,
    this: &'static mut Memory,
    people: Vec<&'static mut Memory>,
    list: &'static mut Memory,
    order: &'static mut Memory,
}

impl<'g> Menu<'g> {
    fn new(game: &'g Game) -> Self {
        /// The kinds of parts that count, as numbers.
        const KINDS_THAT_COUNT: usize = 0x1_4378_2bd0;

        let [this, list, order] = [(); 3].map(|()| kept());
        let of_people = functions(&[
            (0x3f0, stand_ins::is_child as *const c_void),
            (0x460, model as *const c_void),
            (0x600, is_dead as *const c_void),
            (0x638, stand_ins::heading as *const c_void),
        ]);
        let of_keywords = functions(&[(0x8, stand_ins::has_keyword as *const c_void)]);
        let people = (0..COUNT).map(|_| {
            let person = kept();
            person.set(0, of_people);
            person.set(0x50, of_keywords);
            person.set(0x300, person.address());
            person.set(0x1a, 0x41u8);
            person
        });
        this.set(object::TARGETS, list.address());
        this.set(object::ORDER, order.address());
        // Both have room for more than there are.
        this.set(object::TARGETS + 8, 64u32);
        this.set(object::ORDER + 8, 64u32);
        this.set(object::KINDS, 1u32 << 31);
        // SAFETY: the signatures of the constructors of these lists, and the list of numbers of the game.
        unsafe {
            let parts = game.function::<unsafe extern "win64" fn(usize, u32)>(0x1_40be_33d0);
            parts(this.address() + object::PARTS, 0);
            let plan = game.function::<unsafe extern "win64" fn(usize, u32)>(0x1_40be_32f0);
            plan(this.address() + object::PLAN, 0);
            for kind in *game.global::<[u32; 16]>(KINDS_THAT_COUNT) {
                this.set(object::KINDS + 8 + kind as usize, 1u8);
            }
        }
        Self { game, this, people: people.collect(), list, order }
    }

    /// Lets these be all targets, in this order.
    fn set_targets(&mut self, count: usize) {
        for (place, person) in self.people.iter().enumerate() {
            self.list.set(place * 8, person.address());
            self.order.set(place * 8, [place as u32, 0]);
        }
        self.this.set(object::TARGET_COUNT, count as u32);
        self.this.set(object::ORDER_COUNT, count as u32);
        facts(|facts| facts.people = self.people.iter().map(|person| person.address()).collect());
        // The stand-ins do not count who holds somebody, but the game gives them back.
        for person in &mut self.people {
            person.set(0x28, 1_000_000u32);
        }
    }

    fn call<R>(&mut self, address: usize, argument: usize) -> R {
        // SAFETY: all that the tests call have such signatures.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(usize, usize) -> R>(address)(self.this.address(), argument)
        }
    }
}

/// Where somebody here has their model, and whether they are dead.
const MODEL: usize = 0x3000;
const IS_DEAD: usize = 0x3008;

unsafe extern "win64" fn model(person: *const u8) -> usize {
    // SAFETY: the place for it in the object of the test.
    unsafe { person.add(MODEL).cast::<usize>().read() }
}

unsafe extern "win64" fn is_dead(person: *const u8, _: bool) -> bool {
    // SAFETY: as above.
    unsafe { person.add(IS_DEAD).read() != 0 }
}

/// Runs a test with the menu.
fn with_menu(action: impl FnOnce(&Game, Menu<'_>, Random)) {
    let mut game = prepared();
    // SAFETY: the stand-ins take the arguments of the originals that they look at.
    unsafe {
        with_all(&mut game, &REPLACED, |game| {
            FACTS.set(Facts { missing: 9, ..Facts::default() });
            action(game, Menu::new(game), Random::new(1));
        });
    }
}

fn vector(random: &mut Random, size: f32) -> Vec3 {
    Vec3::new(random.unit() - 0.5, random.unit() - 0.5, (random.unit() - 0.5) * 0.3) * 2.0 * size
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_people_are_targets() {
    with_menu(|game, mut menu, mut random| {
        const IS_VALID: usize = 0x1_40bd_48b0;
        let [cell, node, refraction] = [(); 3].map(|()| kept());
        menu.set_targets(1);
        let mut count = 0;
        for _ in 0..20_000 {
            let mut one_in = |count: u32| random.below(count) == 0;
            let ours = Candidate {
                is_attached: !one_in(12),
                has_model: !one_in(12),
                is_drawn: one_in(2),
                person: (!one_in(4)).then(|| Somebody {
                    is_child: false,
                    is_excluded: one_in(12),
                    is_ghost: one_in(12),
                    fades: (!one_in(12)).then(|| one_in(12)),
                    is_dead: one_in(4),
                    is_down: one_in(4),
                    is_cloaked: one_in(12),
                }),
            };
            let only_drawn = one_in(2);
            let somebody = ours.person.unwrap_or_default();
            let person = &mut menu.people[0];
            person.set(0x28, 1_000_000u32);
            person.set(0x1a, if ours.person.is_some() { 0x41u8 } else { 0x2d });
            person.set(0xb8, cell.address());
            cell.set(0x44, if ours.is_attached { 8u8 } else { 4 });
            person.set(0x2d0, if somebody.is_excluded { 1u32 << 26 } else { 0 });
            person.set(0x300, if somebody.fades.is_some() { cell.address() } else { 0 });
            person.set(0x130, if somebody.is_down { 7u32 << 17 } else { 2 << 17 });
            person.set(MODEL, if ours.has_model { node.address() } else { 0 });
            person.set(IS_DEAD, u8::from(somebody.is_dead));
            node.set(8, 1_000_000u32);
            node.set(0x108, if ours.is_drawn { 1u64 << 42 } else { 0 });
            refraction.set(0x18, if somebody.is_cloaked { 0.5f32 } else { 0.0 });
            facts(|facts| {
                facts.is_ghost = somebody.is_ghost;
                facts.fade = u32::from(somebody.fades == Some(true));
                facts.refraction = refraction.address();
            });
            // SAFETY: the signature of `IsValidVATSTarget`.
            let theirs =
                unsafe { game.function::<unsafe extern "win64" fn(&u32, bool) -> bool>(IS_VALID)(&1, only_drawn) };
            assert_eq!(ours.is_valid(only_drawn), theirs, "{ours:?} {only_drawn}");
            count += u32::from(theirs);
        }
        assert!((3000..17_000).contains(&count), "{count}");
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn targets_have_the_same_order() {
    with_menu(|game, mut menu, mut random| {
        const COLLECT: usize = 0x1_40bd_a3c0;
        const COMPARE: usize = 0x1_40bd_e7b0;
        const CYCLE: usize = 0x1_40bd_9740;
        /// The list of all who could be targets, which are one after the other, and how many there are.
        const CANDIDATES: usize = 0x1_45a6_8fa8;
        const CANDIDATE_COUNT: usize = 0x1_45a6_8fb8;

        let [player, cell, model, candidates] = [(); 4].map(|()| kept());
        player.set(0, functions(&[(0x638, stand_ins::heading as *const c_void)]));
        cell.set(0x44, 8u8);
        set_player(game, player);
        for person in &mut menu.people {
            person.set(0xb8, cell.address());
            person.set(MODEL, model.address());
        }
        for number in 0..4000 {
            let settings: TargetSettings = game.settings(if number % 2 == 0 { 0 } else { number });
            let count = 1 + random.below(COUNT as u32) as usize;
            menu.set_targets(count);
            let view = View {
                position: vector(&mut random, 500.0),
                turn: Mat3::from_euler(EulerRot::ZXY, random.unit() * 6.0, random.unit() - 0.5, 0.0),
            };
            let is_hostile: Vec<_> = (0..COUNT).map(|_| random.below(2) == 0).collect();
            let list: Vec<_> = (0..count)
                .map(|who| {
                    let position = vector(&mut random, 2000.0);
                    let is_actor = random.below(6) != 0;
                    menu.people[who].set(POSITION, position);
                    menu.people[who].set(0x1a, if is_actor { 0x41u8 } else { 0x2d });
                    Target { key: key(who), position, middle: position, is_peaceful: is_actor && !is_hostile[who] }
                })
                .collect();
            facts(|facts| facts.is_hostile = is_hostile);

            let forward = view.turn.y_axis;
            let closure = [menu.this.address(), (&raw const view.position).addr(), (&raw const forward).addr()];
            // SAFETY: the signature of the function that compares two targets. It gets what it remembers.
            let first = unsafe {
                let compare = game.function::<unsafe extern "win64" fn(&[usize; 3], u32, u32) -> i32>(COMPARE);
                (1..count as u32).fold(0, |best, next| if compare(&closure, next, best) < 0 { next } else { best })
            };
            let heading = random.unit() * 6.0;
            let place = vector(&mut random, 500.0);
            let mut ours = Targets::new(list.iter().copied(), place, heading);
            ours.choose_first(&settings, &view);
            assert_eq!(
                ours.chosen().map(|target| person(target.key)),
                Some(first as usize),
                "{number}: {list:?} {view:?}"
            );

            // The list of the game has those whom the player sees, and the one who is chosen.
            let chosen = (random.below(3) != 0).then(|| random.below(count as u32) as usize);
            let is_seen: Vec<_> = (0..count).map(|_| random.below(3) != 0).collect();
            menu.this.set(object::TARGET, chosen.map_or(-1, |chosen| chosen as i32));
            model.set(8, 1_000_000u32);
            for (who, &is_seen) in is_seen.iter().enumerate() {
                candidates.set(who * 0x20, who as u32 + 1);
                candidates.set(who * 0x20 + 0x1c, u8::from(is_seen));
            }
            // SAFETY: the game's own list.
            unsafe {
                *game.global::<usize>(CANDIDATES) = candidates.address();
                *game.global::<u32>(CANDIDATE_COUNT) = count as u32;
            }
            facts(|facts| facts.heading = heading);
            player.set(POSITION, place);
            menu.call::<()>(COLLECT, 0);
            let there = |who: usize| is_seen[who] || chosen == Some(who);
            let listed = Targets::new(list.iter().filter(|target| there(person(target.key))).copied(), place, heading);
            let listed: Vec<_> = listed.list().iter().map(|target| person(target.key)).collect();
            let theirs: Vec<_> = (0..menu.this.get::<u32>(object::ORDER_COUNT) as usize)
                .map(|number| {
                    let place: u32 = menu.order.get(number * 8);
                    let address: usize = menu.list.get(place as usize * 8);
                    menu.people.iter().position(|person| person.address() == address).unwrap()
                })
                .collect();
            assert_eq!(listed, theirs, "{number}: {list:?} from {place} with {heading}");

            // Going through them.
            menu.set_targets(count);
            let now = ours.list().iter().position(|target| Some(target.key) == ours.chosen().map(|now| now.key));
            let right = random.below(2) == 0;
            menu.this.set(object::TARGET, now.map_or(-1, |now| now as i32));
            menu.call::<()>(CYCLE, usize::from(right));
            ours.cycle(right);
            let chosen = facts(|facts| facts.chosen.take()).unwrap() as usize;
            assert_eq!(ours.chosen(), ours.list().get(chosen));
        }
    });
}

/// Lets the game have the bodies of the plugins, and the values of their parts.
fn bodies(game: &Game) -> Vec<(&'static BodyParts, usize)> {
    const PARTS: usize = 0x58;
    const VALUE: usize = 0x100;
    const KIND: usize = 0x170;
    const CONDITION: u32 = 5;

    let owned = owned();
    let [condition, other] = [(); 2].map(|()| kept());
    condition.set(KIND, CONDITION);
    other.set(KIND, 0u32);
    let bodies = owned.forms.body_parts.iter().map(|form| {
        let GameForm { address } = owned.read(game, form.id);
        for part in &form.data.parts {
            let value = part.numbers.actor_value.map_or(0, |value| {
                let kind = owned.forms.get(value).map(|value| value.data.kind);
                if kind == Some(ActorValueKind::Condition) { condition.address() } else { other.address() }
            });
            // SAFETY: the game's list of parts by their kinds, and the link of a part that it would set later.
            unsafe {
                let part = *((address + PARTS + usize::from(part.numbers.kind) * 8) as *const usize);
                ((part + VALUE) as *mut usize).write(value);
            }
        }
        (&form.data, address)
    });
    bodies.collect()
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn bodies_have_the_same_parts() {
    with_menu(|game, mut menu, mut random| {
        const COLLECT: usize = 0x1_40bd_a7e0;
        const NEXT: usize = 0x1_40bd_abc0;
        let bodies = bodies(game);
        let model = kept();
        let (mut most, mut shared) = (0, 0);
        for number in 0..6000 {
            menu.set_targets(1);
            model.set(8, 1_000_000u32);
            menu.people[0].set(0x1a, 0x41u8);
            menu.people[0].set(MODEL, model.address());
            menu.this.set(object::TARGET, 0u32);
            let (body, address) = bodies[number % bodies.len()];
            let strikes = random.below(4) == 0;
            menu.this.set(object::STRIKES, u8::from(strikes));
            let is_restricted = random.below(6) == 0;
            let lost = random.number() & random.number() & random.number();
            facts(|facts| {
                facts.body = address;
                facts.is_restricted = is_restricted;
                facts.lost = lost;
                facts.missing = random.below(12);
                facts.lit.clear();
            });
            menu.call::<()>(COLLECT, 0);

            let chooser =
                Chooser { strikes, is_restricted, is_lost: &|limb| lost >> limb & 1 != 0, has_node: &has_node };
            let ours = chooser.parts(body, &owned().forms);
            let count = menu.this.get::<u32>(object::PART_COUNT) as usize;
            let lit = facts(|facts| std::mem::take(&mut facts.lit));
            let theirs: Vec<(u8, Vec<u8>)> = (0..count)
                .map(|place| {
                    let [part, _, effect]: [usize; 3] = menu.this.get(object::PARTS + 8 + place * object::SIZE_OF_PART);
                    let segments = lit.iter().filter(|(other, _)| *other == effect).map(|&(_, segment)| segment);
                    // SAFETY: a part has its kind there.
                    (unsafe { GameForm { address: part }.get(0x115) }, segments.collect())
                })
                .collect();
            let ours: Vec<_> = ours.into_iter().map(|part| (part.part.unwrap().numbers.kind, part.segments)).collect();
            assert_eq!(ours, theirs, "body {number}: {strikes} {is_restricted} {lost:x}");
            shared += u32::from(!strikes && !is_restricted && ours.iter().any(|(_, segments)| segments.len() > 1));
            most = most.max(count);

            let chosen = random.below(count.max(1) as u32) as usize;
            menu.this.set(object::PART, chosen as u32);
            let forward = random.below(2) == 0;
            let next: i32 = menu.call(NEXT, usize::from(!forward));
            assert_eq!(next_part(chosen, count, forward).map_or(-1, |next| next as i32), next);
        }
        assert!(most > 4 && shared > 100, "{most} parts at most, {shared} bodies with parts of the same name");
    });
}

/// A step: its action, its target, the bits of its cost, how many shots it has and how many are loaded, and whether it
/// hits.
type StepOfGame = (u32, usize, u32, [u32; 2], bool);

/// What is planned, as the game has it.
fn plan_of(menu: &Menu<'_>) -> Vec<Vec<StepOfGame>> {
    let groups = menu.this.get::<u32>(object::GROUP_COUNT) as usize;
    (0..groups)
        .map(|group| {
            let group = object::PLAN + 8 + group * object::SIZE_OF_GROUP;
            let count = menu.this.get::<u32>(group + 0xb0) as usize;
            (0..count)
                .map(|step| {
                    let step = group + 8 + step * 0x38;
                    let target = menu.this.get::<usize>(step);
                    let target = menu.people.iter().position(|person| person.address() == target).unwrap();
                    let [action, shots, loaded, cost]: [u32; 4] = menu.this.get(step + 0x18);
                    (action, target, cost, [shots, loaded], menu.this.get::<u8>(step + 0x30) != 0)
                })
                .collect()
        })
        .collect()
}

#[test]
#[ignore = "needs the game's executable and plugins"]
#[expect(clippy::too_many_lines, reason = "everything that one can do with a plan, one after the other")]
fn the_same_is_planned() {
    with_menu(|game, mut menu, mut random| {
        const QUEUE: usize = 0x1_40bd_8890;
        const CANCEL: usize = 0x1_40bd_9900;
        const CHECK: usize = 0x1_40bd_eb90;
        const ROUNDS: usize = 0x1_40bd_5720;
        const BEGIN: usize = 0x1_40bd_e4a0;
        const KINDS: [WeaponKind; 6] = [
            WeaponKind::HandToHand,
            WeaponKind::OneHandSword,
            WeaponKind::TwoHandAxe,
            WeaponKind::Gun,
            WeaponKind::Gun,
            WeaponKind::Grenade,
        ];
        let bodies = bodies(game);
        let [player, weapon, ammo, part, node] = [(); 5].map(|()| kept());
        set_player(game, player);
        player.set(0x58, functions(&[(8, stand_ins::action_points as *const c_void)]));
        weapon.set(0, functions(&[]));
        weapon.set(0x1a8, 0usize);
        let (mut steps, mut reloads) = (0, 0);
        for number in 0..3000u32 {
            let settings: PlanSettings = game.settings(0);
            let mut one_in = |count: u32| random.below(count) == 0;
            let flags = if one_in(2) { Weapon::IS_AUTOMATIC } else { 0 } | if one_in(4) { 1 << 3 } else { 0 };
            let (has_weapon, has_ammo, is_free, is_long) = (!one_in(6), !one_in(5), one_in(8), one_in(3));
            let kind = KINDS[random.below(6) as usize];
            let arm = has_weapon.then_some(Arm {
                flags,
                kind: Some(kind),
                capacity: random.below(12) as u16,
                has_long_bursts: is_long,
            });
            let total = random.below(40);
            let perks = Perks { factor: 0.5 + random.unit(), bonus: 0.0 };
            perks::set(perks);
            let base_cost = random.unit() * 40.0;
            let arsenal = Arsenal {
                weapon: arm,
                bullets: has_ammo.then_some(if is_free { u32::MAX } else { total }),
                loaded: random.below(12).min(total),
                cost: if has_weapon { perks.change(places::COST, base_cost) } else { base_cost },
                reload_cost: random.unit() * 20.0,
                action_points: random.unit() * 300.0,
            };
            weapon.set(0x2a8, flags);
            weapon.set(0x2cf, kind as u8);
            weapon.set(0x2c8, arm.map_or(0, |arm| arm.capacity));
            weapon.set(KEYWORDS, functions(&[(8, has_long_bursts as *const c_void)]));
            weapon.set(KEYWORDS + 8, u8::from(is_long));
            ammo.set(0x16c, if is_free { 2u8 } else { 0 });
            facts(|facts| {
                facts.weapon = if has_weapon { weapon.address() } else { 0 };
                facts.ammo = if has_ammo { ammo.address() } else { 0 };
                facts.total = if has_ammo { total } else { 0 };
                facts.loaded = arsenal.loaded;
                facts.cost = base_cost;
                facts.reload_cost = arsenal.reload_cost;
                facts.action_points = arsenal.action_points;
                facts.is_restricted = false;
            });
            let is_blow = strikes(arm.and_then(|arm| arm.kind));
            menu.this.set(object::STRIKES, u8::from(is_blow));
            // SAFETY: the signature of `GetNumVATSRoundsToFire`, which gets a copy of what the player holds.
            let rounds = unsafe {
                let mut object = [if has_weapon { weapon.address() } else { 0 }, 0];
                game.function::<unsafe extern "win64" fn(&mut [usize; 2]) -> u32>(ROUNDS)(&mut object)
            };
            assert_eq!(settings.shots_of(arm.as_ref()), rounds);

            let mut plan = Plan::default();
            for _ in 0..random.below(20) {
                menu.set_targets(4);
                for memory in [&mut *part, &mut *node] {
                    memory.set(8, 1_000_000u32);
                }
                if random.below(6) == 0 {
                    menu.call::<()>(CANCEL, 0);
                    plan.take_back();
                } else {
                    let target = random.below(4) as usize;
                    let chance = if random.below(12) == 0 { 0.0 } else { random.unit() };
                    menu.this.set(object::TARGET, target as u32);
                    menu.this.set(object::PART, 0u32);
                    menu.this.set(object::PART_COUNT, 1u32);
                    part.set(0x115, 6u8);
                    menu.this.set(object::PARTS + 8, [part.address(), node.address()]);
                    menu.this.set(object::PARTS + 8 + 0x2c, chance);
                    let seed = random.number();
                    let wish = Wish { target: key(target), part: Some(6), chance };
                    // Who is refused is told why, which the game does in between.
                    let _ = plan.add(&settings, &arsenal, &wish, &mut Random::new(seed));
                    game.random(seed);
                    menu.call::<()>(QUEUE, 0);
                }
                let ours: Vec<Vec<_>> = plan.groups().iter().map(|group| group.iter().map(line).collect()).collect();
                assert_eq!(ours, plan_of(&menu), "plan {number} with {arsenal:?}");
            }

            // What becomes of it.
            let (body, address) = bodies[number as usize % bodies.len()];
            facts(|facts| facts.body = address);
            let seed = random.number();
            let limbs = limbs_for_blows(body, &owned().forms);
            let ours = plan.commands(&settings, &arsenal, |_| limbs.clone(), &mut Random::new(seed));
            game.random(seed);
            menu.set_targets(4);
            let mut number_of_group = 0;
            for (place, group) in plan.groups().iter().enumerate() {
                let Some(attack) = group.iter().position(|step| step.action.is_attack()) else { continue };
                let step = object::PLAN + 8 + place * object::SIZE_OF_GROUP + 8 + attack * 0x38;
                let memory = kept_command(game);
                // SAFETY: the signature of `InitializeVATSPlaybackCommand`.
                unsafe {
                    let begin = game.function::<unsafe extern "win64" fn(usize, usize, usize)>(BEGIN);
                    begin(menu.this.address(), memory, menu.this.address() + step);
                }
                let theirs = GameForm { address: memory };
                let ours = &ours[number_of_group];
                number_of_group += 1;
                // SAFETY: a command has all of these.
                unsafe {
                    assert_eq!(action_number(ours.deed), theirs.get::<u32>(command::ACTION));
                    assert_eq!(
                        ours.target.map_or(0, |target| person(target) as u32 + 1),
                        theirs.get::<u32>(command::TARGET)
                    );
                    assert_eq!(ours.limb.map(u32::from), Some(theirs.get::<u32>(0xc)), "{limbs:?}");
                    assert_eq!(state_of(ours.state), theirs.get::<u16>(command::STATE));
                    assert_eq!(ours.loaded, theirs.get::<u32>(command::LOADED));
                    if u32::from(ours.shots) == group[attack].shots {
                        assert_eq!(ours.fake_part.to_bits(), theirs.get::<u32>(command::FAKE_PART));
                        assert!((ours.cost - theirs.get::<f32>(command::COST)).abs() < 1e-4);
                    }
                }
            }
            steps += plan.steps().count();
            reloads += plan.steps().filter(|step| step.action == Action::Reload).count();

            // Those who are gone or too far away are not planned for any more.
            if is_blow || number % 2 == 0 {
                let there = random.below(5) as usize;
                let reach = random.unit() * 3000.0;
                let place = vector(&mut random, 1000.0);
                player.set(POSITION, place);
                let places: Vec<_> = (0..4).map(|_| vector(&mut random, 1000.0)).collect();
                for (person, place) in menu.people.iter_mut().zip(&places) {
                    person.set(POSITION, *place);
                }
                menu.set_targets(there);
                menu.this.set(MOST_DISTANCE, reach);
                let (mut any, mut kept_groups) = (0u8, Vec::new());
                for group in 0..plan.groups().len() {
                    let mut goes = 0u8;
                    let closure = [menu.this.address(), (&raw mut any).addr()];
                    let address = menu.this.address() + object::PLAN + 8 + group * object::SIZE_OF_GROUP;
                    // SAFETY: the signature of what decides about each group.
                    unsafe {
                        let check =
                            game.function::<unsafe extern "win64" fn(&[usize; 2], usize, &mut u8) -> u32>(CHECK);
                        check(&closure, address, &mut goes);
                    }
                    if goes == 0 {
                        kept_groups.push(plan.groups()[group].clone());
                    }
                }
                let [is_changed, _] = plan.check(
                    |target| person(target) < there,
                    is_blow.then_some(reach),
                    |target| (place - places[person(target)]).length(),
                );
                assert_eq!(plan.groups(), kept_groups);
                assert_eq!(is_changed, any != 0);
            }
            // The next one begins anew.
            while menu.this.get::<u32>(object::GROUP_COUNT) > 0 {
                menu.set_targets(4);
                menu.call::<()>(CANCEL, 0);
            }
        }
        println!("{steps} steps, {reloads} of them to load the weapon");
        assert!(steps > 5000 && reloads > 300);
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn a_stick_and_the_middle_of_the_picture_choose_the_same() {
    /// What comes on top while the menu waits for the player.
    const MORE: [(usize, *const c_void); 9] = [
        (0x1_40bd_5630, stand_ins::yes as *const c_void),
        (0x1_40bd_a210, nothing as *const c_void),
        (0x1_40bd_e3c0, nothing as *const c_void),
        (0x1_40bd_e050, nothing as *const c_void),
        (0x1_40d3_c6b0, nothing as *const c_void),
        (0x1_40fe_4ed0, nothing as *const c_void),
        (0x1_40d7_20c0, nothing as *const c_void),
        (0x1_40d9_82c0, nothing as *const c_void),
        (0x1_40bd_4620, middle as *const c_void),
    ];
    const UPDATE: usize = 0x1_40bd_be40;
    /// Where the menu has how its camera is turned, as rows, and where it is.
    const TURN: usize = 0x120;
    /// Where it has what it waits for, and how the stick for targets is held.
    const STATE: usize = 0x1238;
    const STICK: usize = 0x1530;
    const LIMB: u32 = 3;
    const MIDDLE: u32 = 4;

    /// The middle of somebody's body, which they have beside where they stand.
    unsafe extern "win64" fn middle(person: usize, out: &mut Vec3) {
        // SAFETY: the test has it there.
        *out = unsafe { *((person + BODY) as *const Vec3) };
    }
    const BODY: usize = 0x3010;

    let mut game = prepared();
    let all: Vec<_> = REPLACED.iter().copied().chain(MORE).collect();
    // SAFETY: the stand-ins take the arguments of the originals that they look at.
    unsafe {
        with_all(&mut game, &all, |game| {
            FACTS.set(Facts { missing: 9, ..Facts::default() });
            let (mut menu, mut random) = (Menu::new(game), Random::new(1));
            let player = kept();
            player.set(0x58, functions(&[(8, stand_ins::action_points as *const c_void)]));
            set_player(game, player);
            let mut changes = [0; 2];
            for number in 0..10_000 {
                let settings: TargetSettings = game.settings(if number % 2 == 0 { 0 } else { number });
                let count = 1 + random.below(COUNT as u32) as usize;
                let view = View {
                    position: vector(&mut random, 500.0),
                    turn: Mat3::from_euler(EulerRot::ZXY, random.unit() * 6.0, random.unit() - 0.5, 0.0),
                };
                menu.set_targets(count);
                let list = (0..count).map(|who| {
                    let middle = vector(&mut random, 2000.0);
                    menu.people[who].set(BODY, middle);
                    Target { key: key(who), position: middle, middle, is_peaceful: false }
                });
                // The order of the list does not matter here. It begins with the one who is farthest to the left.
                let mut ours = Targets::new(list, Vec3::ZERO, 0.0);
                for (place, target) in ours.list().iter().enumerate() {
                    menu.order.set(place * 8, [person(target.key) as u32, 0]);
                }
                let chosen = random.below(count as u32);
                ours.choose_again(ours.list().get(chosen as usize).map(|target| target.key));
                menu.this.set(object::TARGET, chosen);
                let axes = [view.turn.x_axis, view.turn.y_axis, view.turn.z_axis].map(|axis| axis.extend(0.0));
                menu.this.set(TURN, axes);
                menu.this.set(TURN + 0x30, view.position);
                let uses_stick = random.below(2) == 0;
                let stick = [random.unit() * 2.0 - 1.0, random.unit() * 2.0 - 1.0];
                menu.this.set(STATE, if uses_stick { LIMB } else { MIDDLE });
                menu.this.set(STICK, if uses_stick { stick } else { [0.0; 2] });
                game.function::<unsafe extern "win64" fn(usize, f32)>(UPDATE)(menu.this.address(), 0.01);
                if uses_stick {
                    ours.choose_towards(&settings, &view, stick);
                } else {
                    ours.choose_faced(&view);
                }
                let theirs = facts(|facts| facts.chosen.take()).unwrap_or(chosen) as usize;
                assert_eq!(ours.chosen(), ours.list().get(theirs), "{number}: {view:?} {stick:?} {:?}", ours.list());
                changes[usize::from(uses_stick)] += u32::from(theirs as u32 != chosen);
            }
            println!("another target by the middle of the picture, and by the stick: {changes:?}");
            assert!(changes.iter().all(|&count| count > 1000));
        });
    }
}

/// What each command does here.
const DAMAGE: f32 = 12.5;

#[test]
#[ignore = "needs the game's executable and plugins"]
#[expect(clippy::too_many_lines, reason = "most of it sets up what the game reads")]
fn perks_help_the_same_way() {
    /// What comes on top when the menu shows what is planned.
    const MORE: [(usize, *const c_void); 8] = [
        (0x1_420f_f050, nothing as *const c_void),
        (0x1_420c_2970, nothing as *const c_void),
        (0x1_420f_0a60, nothing as *const c_void),
        (0x1_40bd_e050, nothing as *const c_void),
        (0x1_40fd_ffa0, stand_ins::foresee as *const c_void),
        (0x1_40be_7030, nothing as *const c_void),
        (0x1_40be_7330, stand_ins::show_health as *const c_void),
        (0x1_402b_fcd0, nothing as *const c_void),
    ];
    const QUEUE: usize = 0x1_40bd_8890;
    const REFRESH: usize = 0x1_40bd_d3e0;
    /// Where the game has who hears of targets and of their health.
    const LISTENERS: [usize; 2] = [0x1_45a6_4320, 0x1_45a6_4348];
    /// Where the menu has how far one can strike, from where on distance helps, and how much.
    const AFAR: usize = 0x15bc;
    /// Where it has the command with which it foresees harm.
    const FORESEEN: usize = 0x1510;

    let mut game = prepared();
    let all: Vec<_> = REPLACED.iter().filter(|(address, _)| *address != REFRESH).copied().chain(MORE).collect();
    let counts = RefCell::new([0; 2]);
    // SAFETY: the stand-ins take the arguments of the originals that they look at.
    unsafe {
        with_all(&mut game, &all, |game| {
            FACTS.set(Facts { missing: 9, ..Facts::default() });
            let (mut menu, mut random) = (Menu::new(game), Random::new(1));
            let [player, weapon, ammo, listener, node] = [(); 5].map(|()| kept());
            let parts = [(); 3].map(|()| kept());
            set_player(game, player);
            let values = functions(&[
                (0x8, stand_ins::health as *const c_void),
                (0x10, stand_ins::full_health as *const c_void),
            ]);
            player.set(0x58, functions(&[(8, stand_ins::action_points as *const c_void)]));
            for person in &mut menu.people {
                person.set(0x58, values);
            }
            for place in LISTENERS {
                *game.global::<usize>(place) = listener.address();
            }
            menu.this.set(FORESEEN, kept_command(game));
            for number in 0..4000 {
                let settings: PlanSettings = game.settings(0);
                let is_blow = random.below(3) == 0;
                let kind = if is_blow { WeaponKind::OneHandSword } else { WeaponKind::Gun };
                let arsenal = Arsenal {
                    weapon: Some(Arm { flags: 0, kind: Some(kind), capacity: 6, has_long_bursts: false }),
                    bullets: (!is_blow).then_some(50),
                    loaded: 1 + random.below(6),
                    cost: 1.0,
                    reload_cost: 1.0,
                    action_points: 1000.0,
                };
                weapon.set(0x2cf, kind as u8);
                weapon.set(0x2c8, 6u16);
                facts(|facts| {
                    facts.weapon = weapon.address();
                    facts.ammo = if is_blow { 0 } else { ammo.address() };
                    (facts.total, facts.loaded) = (50, arsenal.loaded);
                    (facts.cost, facts.reload_cost, facts.action_points) = (1.0, 1.0, 1000.0);
                    facts.health = [random.unit() * 200.0 - 10.0, random.unit() * 200.0];
                });
                menu.this.set(object::STRIKES, u8::from(is_blow));
                menu.set_targets(5);
                let place = vector(&mut random, 500.0);
                player.set(POSITION, place);
                let places: Vec<_> = (0..5).map(|_| vector(&mut random, 500.0)).collect();
                for (person, place) in menu.people.iter_mut().zip(&places) {
                    person.set(POSITION, *place);
                }
                for (kind, part) in parts.iter().enumerate() {
                    (part.address() as *mut u8).add(0x115).write(kind as u8);
                    node.set(8, 1_000_000u32);
                    let entry = object::PARTS + 8 + kind * object::SIZE_OF_PART;
                    menu.this.set(entry, [part.address(), node.address()]);
                    menu.this.set(entry + 0x2c, 1.0f32);
                }
                menu.this.set(object::PART_COUNT, 3u32);

                // Without changes while the plan is made, as the menu asks about perks then too.
                perks::set(Perks { factor: 1.0, bonus: 0.0 });
                let mut plan = Plan::default();
                let count = random.below(8);
                let (mut target, mut part) = (0, 0);
                for step in 0..=count {
                    if random.below(2) == 0 {
                        target = random.below(5) as usize;
                    }
                    part = random.below(3) as u8;
                    menu.this.set(object::TARGET, target as u32);
                    menu.this.set(object::PART, u32::from(part));
                    if step < count {
                        let wish = Wish { target: key(target), part: Some(part), chance: 1.0 };
                        assert_eq!(plan.add(&settings, &arsenal, &wish, &mut Random::new(1)), Ok(()));
                        menu.call::<()>(QUEUE, 0);
                    }
                }

                let perks = Perks { factor: 1.0 + random.unit(), bonus: random.unit() * 0.5 };
                let change = |place, number| perks.change(place, number);
                let boosts = if is_blow { Boosts::of_blows(&settings, change) } else { Boosts::of_shots(change) };
                perks::set(perks);
                if let Some(afar) = boosts.afar {
                    menu.this.set(AFAR, afar.reach);
                    menu.this.set(AFAR + 8, [afar.from, afar.factor]);
                } else {
                    menu.this.set(AFAR, 400.0f32);
                    menu.this.set(AFAR + 8, [400.0f32, 1.0]);
                }
                facts(|facts| facts.foreseen.clear());
                menu.set_targets(5);
                menu.call::<()>(REFRESH, 1);

                plan.strengthen(&boosts, |target| (place - places[person(target)]).length());
                let to_target = |step: &&Step| step.action.is_attack() && step.target == key(target);
                let mut ours: Vec<_> = plan
                    .steps()
                    .filter(to_target)
                    .map(|step| (step.damage_factor.to_bits(), step.is_critical))
                    .collect();
                let (factor, is_critical) = plan.boost_of_next(&boosts, key(target), Some(part));
                ours.push((factor.to_bits(), is_critical));
                let (theirs, [health, full], shown) =
                    facts(|facts| (facts.foreseen.clone(), facts.health, facts.shown));
                assert_eq!(ours, theirs, "plan {number}: {boosts:?} {:?}", plan.groups());
                let left = health_left(health, full, DAMAGE * ours.len() as f32);
                assert!((left * 100.0 - shown).abs() < 1e-3, "{left} here, {shown} in the game");
                counts.borrow_mut()[0] += ours.len();
                counts.borrow_mut()[1] += ours.iter().filter(|(_, is_critical)| *is_critical).count();

                while menu.this.get::<u32>(object::GROUP_COUNT) > 0 {
                    menu.set_targets(5);
                    menu.call::<()>(0x1_40bd_9900, 0);
                }
            }
        });
    }
    let [all, critical] = counts.into_inner();
    println!("{all} attacks, {critical} of them critical");
    assert!(critical > 500 && critical < all);
}

/// Where a weapon has the part that knows its keywords.
const KEYWORDS: usize = 0x158;
/// Where the menu has how far away somebody may be for whom a blow is planned.
const MOST_DISTANCE: usize = 0x15c0;

unsafe extern "win64" fn has_long_bursts(keywords: *const u8, _: usize, _: usize) -> bool {
    // SAFETY: the test has it beside them.
    unsafe { keywords.add(8).read() != 0 }
}

fn kept_command(game: &Game) -> usize {
    let command = kept();
    // SAFETY: the signature of the constructor of `VATSCommand`.
    unsafe { game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_40fd_f800)(command) };
    command.set(0, 1_000_000u32);
    command.address()
}

/// A step of ours in numbers.
fn line(step: &Step) -> (u32, usize, u32, [u32; 2], bool) {
    let action = action_number(f4_gameplay::vats::command::Deed::Act(step.action));
    (action, person(step.target), step.cost.to_bits(), [step.shots, step.loaded], step.hits)
}
