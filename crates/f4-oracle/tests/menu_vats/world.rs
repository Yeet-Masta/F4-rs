//! The made-up world that both menus see, and the same rules for ours that the game has.

use std::cell::RefCell;

use f4_ai::{
    combat::weapons::rating::AttackRates,
    perks::Place,
    values::{Action, ActionCosts, Setting},
};
use f4_core::random::Random;
use f4_forms::{
    actor_value::ActorValueKind,
    body::BodyParts,
    equipment::{Weapon, WeaponKind},
    instance::{Assembly, MadeWeapon},
};
use f4_gameplay::vats::{
    chance::{self, ChanceSettings, Mark, Marksman, WeaponAccuracy, strikes},
    command::{Command, Deed, State},
    plan::{Arm, Arsenal, places},
    targets::View,
};
use f4_oracle::game::Game;
use f4_ui::menus::vats::Celebration;
use f4_world::ReferenceKey;
use glam::{EulerRot, Mat3, Vec3, Vec3Swizzles};
use slotmap::{Key, KeyData};

use super::{owned::owned, perks::Perks};

/// How many there are. The last one is a thing that flies.
pub const PEOPLE: usize = 6;
pub const THING: usize = PEOPLE - 1;
/// How many kinds of resistances the game has, and the numbers by which movies know them.
pub const RESISTANCES: usize = 9;
/// What an attack does before perks.
pub const DAMAGE: f32 = 12.5;

pub fn key(who: usize) -> ReferenceKey {
    KeyData::from_ffi(1 << 32 | (who as u64 + 1)).into()
}

pub fn person(key: ReferenceKey) -> usize {
    (key.data().as_ffi() as u32 - 1) as usize
}

/// Somebody or something that can be a target.
#[derive(Clone, Debug, Default)]
pub struct Somebody {
    pub position: Vec3,
    pub middle: Vec3,
    pub is_hostile: bool,
    pub is_restricted: bool,
    pub is_valid: bool,
    pub is_dead: bool,
    pub is_attached: bool,
    /// Whether the mouse is at them.
    pub is_at_mouse: bool,
    /// Which body of the plugins they have, the limbs that they lost, and which nodes their model does not have.
    pub body: usize,
    pub lost: u32,
    pub missing: u32,
    pub level: u16,
    /// How much of a limb's health is left.
    pub limb_health: f32,
    /// Their health now, and without any harm.
    pub health: [f32; 2],
    pub resistances: [f32; RESISTANCES],
    pub immune: u16,
    /// How long the way to them is, if there is one.
    pub way: Option<f32>,
}

/// A command while the plan is carried out.
#[derive(Clone, Copy, Debug)]
pub struct Waiting {
    pub number: u32,
    pub action: Action,
    pub target: usize,
    pub can_be_critical: bool,
    pub is_critical: bool,
    pub costs_charge: bool,
}

#[derive(Clone, Debug)]
pub struct World {
    pub people: [Somebody; PEOPLE],
    /// For where things are on the screen, and for chances.
    pub places: u32,
    pub view: View,
    pub player: Vec3,
    pub heading: f32,
    pub weapon: Option<Arm>,
    /// The weapon is one of the owner's, by its place in [`weapons`], and the game's own functions say what it costs and how
    /// well it hits.
    pub owned: Option<usize>,
    pub perception: f32,
    pub has_ammo: bool,
    pub bullets: u32,
    pub loaded: u32,
    pub cost: f32,
    pub reload_cost: f32,
    pub perks: Perks,
    pub has_insight: bool,
    /// Now, and at most.
    pub action_points: [f32; 2],
    pub charge: f32,
    pub saved: u32,
    pub can_choose: bool,
    pub is_sighted: bool,
    pub peeks: bool,
    pub uses_gamepad: bool,
    pub time_factor: f32,
    pub screen: [u32; 2],
    pub mouse: [i32; 2],
    /// Whom the search has found, and whether the player sees them.
    pub found: Vec<(usize, bool)>,
    pub is_waiting: bool,
    /// Whether there is anybody in the picture, before one looks closer.
    pub sees_somebody: bool,
    /// How much one sees of the parts, if anybody has looked.
    pub is_measured: bool,
    /// For the dice of the next attack.
    pub seed: u32,
    pub queue: Vec<Waiting>,
    pub has_critical: bool,
    pub celebration: Option<Celebration>,
}

thread_local! {
    static WORLD: RefCell<Option<World>> = const { RefCell::new(None) };
}

/// Does something with the world.
pub fn world<R>(action: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with_borrow_mut(|world| action(world.as_mut().expect("the test has made it")))
}

pub fn set_world(new: World) {
    WORLD.set(Some(new));
}

fn vector(random: &mut Random, size: f32) -> Vec3 {
    Vec3::new(random.unit() - 0.5, random.unit() - 0.5, (random.unit() - 0.5) * 0.3) * 2.0 * size
}

/// A number for a name.
fn hash(name: &str) -> u32 {
    name.bytes().fold(7, |hash, byte| hash.wrapping_mul(31).wrapping_add(byte.to_ascii_lowercase().into()))
}

/// The texts of the kinds of weapons that matter here.
const KINDS: [WeaponKind; 6] = [
    WeaponKind::HandToHand,
    WeaponKind::OneHandSword,
    WeaponKind::TwoHandAxe,
    WeaponKind::Gun,
    WeaponKind::Gun,
    WeaponKind::Gun,
];

impl World {
    pub fn new(random: &mut Random) -> Self {
        let mut one_in = |count: u32| random.below(count) == 0;
        let flags = if one_in(2) { Weapon::IS_AUTOMATIC } else { 0 } | if one_in(4) { 1 << 3 } else { 0 };
        let (has_weapon, has_ammo, has_long_bursts) = (!one_in(8), !one_in(5), one_in(3));
        let (has_perks, has_insight, peeks, is_sighted) = (!one_in(3), one_in(2), one_in(4), one_in(3));
        let uses_gamepad = one_in(2);
        let kind = KINDS[random.below(6) as usize];
        let capacity = 1 + random.below(12) as u16;
        let weapon = has_weapon.then_some(Arm { flags, kind: Some(kind), capacity, has_long_bursts });
        let has_ammo = has_ammo && weapon.is_some_and(|weapon| !strikes(weapon.kind));
        let bullets = random.below(60);
        let perks = if has_perks {
            Perks { factor: 0.7 + random.unit() * 0.8, bonus: random.unit() * 0.5 }
        } else {
            Perks { factor: 1.0, bonus: 0.0 }
        };
        let screen = [640 + random.below(2000), 480 + random.below(1000)];
        let mut world = Self {
            people: std::array::from_fn(|_| Somebody::default()),
            places: random.number(),
            view: View { position: Vec3::ZERO, turn: Mat3::IDENTITY },
            player: vector(random, 300.0),
            heading: random.unit() * 6.0,
            weapon,
            owned: None,
            perception: 1.0 + random.below(15) as f32,
            has_ammo,
            bullets: if has_ammo { bullets } else { 0 },
            loaded: random.below(12).min(bullets),
            cost: 1.0 + random.unit() * 20.0,
            reload_cost: random.unit() * 10.0,
            perks,
            has_insight,
            action_points: [20.0 + random.unit() * 150.0, 180.0],
            charge: random.unit() * 120.0,
            saved: random.below(3).saturating_sub(1),
            can_choose: true,
            is_sighted,
            peeks,
            uses_gamepad,
            time_factor: 1.0,
            screen,
            // Not in the middle, where the menu can move it.
            mouse: screen.map(|size| (size / 3).cast_signed()),
            found: Vec::new(),
            is_waiting: false,
            sees_somebody: true,
            is_measured: random.below(4) != 0,
            seed: random.number(),
            queue: Vec::new(),
            has_critical: false,
            celebration: None,
        };
        world.people.iter_mut().for_each(|somebody| *somebody = Somebody::new(random));
        world.look(random);
        world.find(random);
        world
    }

    /// The same with a weapon of the owner.
    pub fn with_owned_weapon(random: &mut Random) -> Self {
        let mut world = Self::new(random);
        let place = random.below(weapons().len() as u32) as usize;
        let stats = &weapons()[place].stats;
        world.owned = Some(place);
        world.weapon =
            Some(Arm { flags: stats.flags, kind: stats.kind, capacity: stats.capacity, has_long_bursts: false });
        world.has_ammo = !strikes(stats.kind) && random.below(8) != 0;
        world.bullets = if world.has_ammo { random.below(200) } else { 0 };
        world.loaded = random.below(u32::from(stats.capacity) + 1).min(world.bullets);
        let setting = Setting::Vats { reload_factor: world.perks.change(Place::RELOAD_COST_IN_VATS, 1.0) };
        let costs = ActionCosts::default();
        world.cost = costs.of_attack(Some(stats), setting, false);
        world.reload_cost = costs.of(Action::Reload, setting, false);
        world
    }

    /// Turns the camera.
    pub fn look(&mut self, random: &mut Random) {
        self.view = View {
            position: vector(random, 300.0),
            turn: Mat3::from_euler(EulerRot::ZXY, random.unit() * 6.0, random.unit() - 0.5, 0.0),
        };
    }

    /// Chooses whom the next search finds.
    pub fn find(&mut self, random: &mut Random) {
        let mut order: Vec<_> = (0..PEOPLE).collect();
        for place in (1..PEOPLE).rev() {
            order.swap(place, random.below(place as u32 + 1) as usize);
        }
        order.truncate(random.below(PEOPLE as u32 + 1) as usize);
        self.found = order.into_iter().map(|who| (who, random.below(4) != 0)).collect();
    }

    pub fn strikes(&self) -> bool {
        strikes(self.weapon.and_then(|weapon| weapon.kind))
    }

    pub fn arsenal(&self) -> Arsenal {
        let cost = if self.weapon.is_some() { self.perks.change(places::COST, self.cost) } else { self.cost };
        Arsenal {
            weapon: self.weapon,
            bullets: self.has_ammo.then_some(self.bullets),
            loaded: self.loaded,
            cost,
            reload_cost: self.reload_cost,
            action_points: self.action_points[0],
        }
    }

    /// Whether the model of somebody has a node.
    pub fn has_node(&self, who: usize, name: &str) -> bool {
        hash(name) % 7 != self.people[who].missing
    }

    /// Where a node is as the camera sees it: to the right, up, and away from it.
    pub fn spot(&self, who: usize, name: &str) -> Vec3 {
        let mut random = Random::new(self.places ^ hash(name) ^ (who as u32) << 20);
        let share = |random: &mut Random| random.unit() * 1.6 - 0.3;
        let [right, up] = [(); 2].map(|()| share(&mut random));
        Vec3::new(right, up, if random.below(6) == 0 { -1.0 } else { 1.0 + random.unit() * 3.0 })
    }

    /// The direction from the camera to the mouse, as if it were at the origin.
    pub fn mouse_ray(&self, mouse: [i32; 2]) -> Vec3 {
        let [x, y] = [0, 1].map(|axis| mouse[axis] as f32 / self.screen[axis] as f32);
        Vec3::new(x, 1.0 - y, 1.0).normalize()
    }

    /// How likely an attack with a weapon of the owner hits a part.
    pub fn owned_chance(&self, who: usize, kind: Option<u8>) -> Option<f32> {
        let made = &weapons()[self.owned?];
        let change = |place, number| self.perks.change(place, number);
        let accuracy = WeaponAccuracy::default().of(made, &AttackRates::default(), change(chance::places::CONE, 1.0));
        let somebody = &self.people[who];
        let limb = kind.and_then(|kind| Some((bodies()[somebody.body].part(kind)?.numbers.hit_chance, kind)));
        let mark = Mark {
            // The original adds up the squares in this order.
            distance: (self.player - somebody.position).xzy().length(),
            limb,
            visible: self.sight(who, kind).0,
            cannot_be_struck: false,
        };
        let player = Marksman { perception: self.perception, crippled_arms: 0 };
        Some(ChanceSettings::default().of(player, &mark, &chance::Arm::new(made, accuracy), change))
    }

    /// How much one sees of a part, and how likely a shot hits it.
    pub fn sight(&self, who: usize, kind: Option<u8>) -> (f32, f32) {
        let number = kind.map_or(77, u32::from);
        let mut random = Random::new(self.places ^ number << 8 ^ (who as u32) << 16);
        let visible = if random.below(3) == 0 { 0.0 } else { random.unit() };
        let chance = if random.below(4) == 0 { 0.0 } else { random.unit() * 1.1 };
        (if self.is_measured { visible } else { -1.0 }, chance)
    }

    /// Whether the player can aim at a part, or whether something is in between.
    pub fn is_free(&self, who: usize, kind: Option<u8>) -> bool {
        (self.places >> (kind.unwrap_or(3) % 16) ^ who as u32) % 8 != 0
    }
}

impl Somebody {
    fn new(random: &mut Random) -> Self {
        let position = vector(random, 600.0);
        let health = 20.0 + random.unit() * 200.0;
        let mut one_in = |count: u32| random.below(count) == 0;
        let (is_hostile, is_restricted, is_attached, has_way) = (one_in(2), one_in(6), !one_in(8), !one_in(5));
        Self {
            position,
            middle: position + Vec3::new(0.0, 0.0, 50.0),
            is_hostile,
            is_restricted,
            is_valid: true,
            is_dead: false,
            is_attached,
            is_at_mouse: false,
            body: random.below(bodies().len() as u32) as usize,
            lost: random.number() & random.number() & random.number(),
            missing: random.below(12),
            level: random.below(80) as u16,
            limb_health: random.unit(),
            health: [health, health * (1.0 + random.unit())],
            resistances: std::array::from_fn(|_| {
                if random.below(2) == 0 { 0.0 } else { (random.unit() * 300.0).floor() * 0.5 }
            }),
            immune: (random.number() & random.number()) as u16,
            way: has_way.then(|| random.unit() * 900.0),
        }
    }
}

/// The weapons of the plugins that one can have in the hand, without any parts that were added.
pub fn weapons() -> &'static [MadeWeapon<'static>] {
    static WEAPONS: std::sync::OnceLock<Vec<MadeWeapon<'static>>> = std::sync::OnceLock::new();
    WEAPONS.get_or_init(|| {
        let forms = &owned().forms;
        let made = forms.weapons.iter().map(|form| MadeWeapon::new(form, &Assembly::default(), forms));
        let in_hand = |made: &MadeWeapon<'_>| {
            !matches!(made.stats.kind, None | Some(WeaponKind::Staff | WeaponKind::Grenade | WeaponKind::Mine))
        };
        made.filter(in_hand).collect()
    })
}

pub fn bodies() -> &'static [&'static BodyParts] {
    static BODIES: std::sync::OnceLock<Vec<&'static BodyParts>> = std::sync::OnceLock::new();
    BODIES.get_or_init(|| owned().forms.body_parts.iter().map(|form| &form.data).collect())
}

/// The addresses of the game's forms for [`bodies`], with the values of their parts.
pub fn bodies_of_game(game: &Game) -> Vec<usize> {
    const PARTS: usize = 0x58;
    const VALUE: usize = 0x100;
    const KIND: usize = 0x170;
    const CONDITION: u32 = 5;

    let owned = owned();
    let [condition, other] = [(); 2].map(|()| super::kept());
    condition.set(KIND, CONDITION);
    other.set(KIND, 0u32);
    let bodies = owned.forms.body_parts.iter().map(|form| {
        let address = owned.read(game, form.id).address;
        for part in &form.data.parts {
            let value = part.numbers.actor_value.map_or(0, |value| {
                let kind = owned.forms.get(value).map(|value| value.data.kind);
                if kind == Some(ActorValueKind::Condition) { condition.address() } else { other.address() }
            });
            let part: usize = super::read(address, PARTS + usize::from(part.numbers.kind) * 8);
            super::write(part, VALUE, value);
        }
        address
    });
    bodies.collect()
}

/// The number of an action in the game.
pub fn action_number(action: Action) -> u32 {
    match action {
        Action::Unarmed => 0,
        Action::OneHanded => 1,
        Action::TwoHanded => 2,
        Action::Spell => 3,
        Action::Shot => 4,
        Action::Reload => 5,
        Action::SwitchWeapon => 6,
        Action::DrawWeapon => 7,
        Action::Heal => 8,
    }
}

/// A command that is planned, in one line.
pub fn planned(command: &Command) -> String {
    let Deed::Act(action) = command.deed else { unreachable!("the player only plans actions") };
    let target = command.target.map(person);
    let (shots, cost, hits) = (command.shots, command.cost, command.is(State::HITS));
    planned_line(action_number(action), target.map_or(0, |target| target + 1), shots, cost, hits)
}

pub fn planned_line(action: u32, target: usize, shots: u8, cost: f32, hits: bool) -> String {
    format!("plan {action} for {target}: {shots} shots, {cost:.3} points, {hits}")
}
