//! Made-up fighters for the game's formulas.
//!
//! The formulas read a few numbers of a fighter and ask other functions of the game about the rest: how wide somebody is,
//! or whether they use magic. Those functions are replaced, and answer with what the scene says.

use std::{cell::Cell, ffi::c_void, ptr};

use f4_ai::combat::formulas::{
    Injuries, Temper,
    guns::{Aim, Gun, Hold},
    temper::{Restraint, SharedTarget},
};
use f4_core::random::Random;
use f4_forms::combat::{CloseMovement, CombatChoices, CombatStyle, FarMovement, FlightStyle, MeleeStyle};
use f4_oracle::game::Game;

/// A piece of the game's memory, in which a test sets what the game reads.
#[repr(C, align(16))]
pub struct Memory<const SIZE: usize>([u8; SIZE]);

impl<const SIZE: usize> Memory<SIZE> {
    fn new() -> Self {
        Self([0; SIZE])
    }

    fn set<T: Copy>(&mut self, offset: usize, value: T) {
        let place = &mut self.0[offset..offset + size_of::<T>()];
        // SAFETY: the place has the size of the value, which has no padding for any `T` in these tests.
        unsafe { place.as_mut_ptr().cast::<T>().write_unaligned(value) };
    }

    fn address(&self) -> usize {
        self.0.as_ptr().expose_provenance()
    }
}

/// Makes up numbers and choices.
pub struct Dice(Random);

impl Dice {
    pub fn new(seed: u32) -> Self {
        Self(Random::new(seed))
    }

    /// True this often.
    pub fn chance(&mut self, chance: f32) -> bool {
        self.0.unit() < chance
    }

    /// A whole number below `count`.
    pub fn below(&mut self, count: u32) -> u32 {
        self.0.below(count)
    }

    /// A number as formulas get them, like those of `f4_oracle::numbers::number`.
    pub fn number(&mut self) -> f32 {
        match self.below(20) {
            0..8 => self.0.between(0.0, 500.0),
            8..12 => self.0.unit(),
            12..14 => self.0.between(-500.0, 0.0),
            14..16 => self.0.between(0.0, 100_000.0),
            16..18 => [0.0, 1.0, -1.0, 100.0][self.below(4) as usize],
            18 => self.0.between(-1e9, 1e9),
            _ => self.0.between(-1e-6, 1e-6),
        }
    }

    /// A number of a style: mostly from 0 to 1.
    fn part(&mut self) -> f32 {
        if self.chance(0.9) { self.0.between(0.0, 1.25) } else { self.number() }
    }

    /// The square of a distance, often a short one.
    fn squared(&mut self) -> f32 {
        let distance = if self.chance(0.9) { self.near_limits(&[256.0, 1_024.0], 5_000.0) } else { self.number() };
        distance * distance
    }

    /// One of the `limits` that the game's own settings have, or a number up to `most`.
    fn near_limits(&mut self, limits: &[f32], most: f32) -> f32 {
        if self.chance(0.15) { limits[self.below(limits.len() as u32) as usize] } else { self.0.between(0.0, most) }
    }

    /// A time of a few seconds, or any.
    fn time(&mut self) -> f32 {
        if self.chance(0.8) { self.near_limits(&[1.0, 5.0, 10.0], 12.0) } else { self.number() }
    }

    /// A combat style with any numbers.
    pub fn style(&mut self) -> CombatStyle {
        CombatStyle {
            general: CombatChoices {
                offensive: self.part(),
                defensive: self.part(),
                group_offensive: self.part(),
                avoid_threat_chance: self.part(),
                dodge_threat_chance: self.part(),
                evade_threat_chance: self.part(),
                ..CombatChoices::default()
            },
            melee: MeleeStyle {
                attack_incapacitated: self.part(),
                power_attack_incapacitated: self.part(),
                power_attack_blocking: self.part(),
                bash: self.part(),
                bash_recoiled: self.part(),
                bash_attack: self.part(),
                bash_power_attack: self.part(),
                special_attack: self.part(),
                block_when_incapacitated: self.part(),
                attack_when_incapacitated: self.part(),
            },
            accuracy: self.part(),
            close: CloseMovement {
                circle: self.part(),
                fallback: self.part(),
                flank_distance: self.part(),
                stalk_time: self.part(),
                charge_distance: self.part(),
                flip_throw_chance: self.part(),
                sprint_charge_chance: self.part(),
                sideswipe_chance: self.part(),
                disengage_chance: self.part(),
                most_throw_targets: self.below(10),
                flank_variance: self.part(),
            },
            far: FarMovement {
                strafe: self.part(),
                adjust_range: self.part(),
                crouch: self.part(),
                wait: self.part(),
                range: self.part(),
            },
            cover_distance: self.part(),
            flight: FlightStyle {
                hover_chance: self.part(),
                dive_bomb_chance: self.part(),
                ground_attack_chance: self.part(),
                hover_time: self.part(),
                ground_attack_time: self.part(),
                perch_attack_chance: self.part(),
                perch_attack_time: self.part(),
                flying_attack_chance: self.part(),
            },
            flags: self.below(32),
        }
    }
}

/// What the replaced functions answer about somebody.
pub struct Answers {
    pub radius: f32,
    pub width: f32,
    pub height: f32,
    pub model_ground_size: f32,
    pub model_height: f32,
    pub extents: f32,
    pub reach: f32,
    pub damage_per_second: f32,
    pub health: f32,
    pub loss: f32,
    pub detection_range: f32,
    pub distance_squared: f32,
    pub distance_to_point_squared: f32,
    pub aim_angles: Option<[f32; 2]>,
    pub soon: [f32; 3],
    pub speed: f32,
    pub crippled: u32,
    pub bullets: [u32; 2],
    pub is_helpless: bool,
    pub is_unarmed: bool,
    pub uses_magic: bool,
    pub is_blocking: bool,
    pub is_attacking: bool,
    pub is_power_attacking: bool,
    pub strikes: bool,
    pub has_shield: bool,
    pub can_move: bool,
    pub can_strafe: bool,
    pub is_mounted_in_air: bool,
    pub hovers: bool,
    pub is_sitting: bool,
    pub sees_point: bool,
    style: usize,
    /// The address of the information about health, which the game should ask for.
    health_info: usize,
    /// The width of the cone that the game asked about last.
    pub cone: Cell<f32>,
    /// How far the game looked ahead.
    pub look_ahead: Cell<f32>,
}

/// An actor of the game, and what the replaced functions say about them.
#[repr(C)]
pub struct Person {
    actor: Memory<0xd00>,
    pub answers: Answers,
}

/// Where an actor has its state for movement, and its actor values.
const MOVEMENT: usize = 0x128;
const VALUES: usize = 0x58;
/// Two words of bits about what an actor does.
const MOVES: usize = 0x130;
const ACTS: usize = 0x134;
const POSITION: usize = 0xd0;
const PROCESS: usize = 0x300;
const CONTROLLER: usize = 0x328;
const TARGET_HANDLE: usize = 0x380;
const RACE: usize = 0x418;
/// How many attack the player.
const ATTACKERS: usize = 0xcc4;

/// Where a form has its type, and the numbers of three types.
const TYPE: usize = 0x1a;
const FURNITURE: u8 = 0x2a;
const ACTOR: u8 = 0x41;
const WEAPON: u8 = 0x2b;

impl Person {
    fn new(dice: &mut Dice) -> Box<Self> {
        let answers = Answers {
            radius: dice.number(),
            width: dice.number(),
            height: dice.number(),
            model_ground_size: dice.number(),
            model_height: dice.number(),
            extents: dice.number(),
            reach: if dice.chance(0.5) { dice.number() } else { dice.near_limits(&[1_024.0], 5_000.0) },
            damage_per_second: dice.number(),
            health: dice.number(),
            loss: if dice.chance(0.1) { 0.25 } else { dice.part() },
            detection_range: dice.0.between(-500.0, 12_000.0),
            distance_squared: dice.squared(),
            distance_to_point_squared: dice.squared(),
            aim_angles: dice.chance(0.8).then(|| [dice.0.between(1.0, 2.5), dice.0.between(1.0, 2.5)]),
            soon: [dice.number(), dice.number(), dice.number()],
            speed: dice.near_limits(&[32.0, 100.0, 250.0], 400.0),
            crippled: dice.below(4),
            bullets: [dice.below(300), dice.below(4)],
            is_helpless: dice.chance(0.3),
            is_unarmed: dice.chance(0.5),
            uses_magic: dice.chance(0.3),
            is_blocking: dice.chance(0.5),
            is_attacking: dice.chance(0.5),
            is_power_attacking: dice.chance(0.3),
            strikes: dice.chance(0.5),
            has_shield: dice.chance(0.5),
            can_move: dice.chance(0.7),
            can_strafe: dice.chance(0.5),
            is_mounted_in_air: dice.chance(0.3),
            hovers: dice.chance(0.5),
            is_sitting: dice.chance(0.2),
            sees_point: dice.chance(0.5),
            style: 0,
            health_info: 0,
            cone: Cell::new(0.0),
            look_ahead: Cell::new(0.0),
        };
        let mut person = Box::new(Self { actor: Memory::new(), answers });
        person.actor.set(TYPE, ACTOR);
        person.actor.set(POSITION, [dice.number(), dice.number(), dice.number()]);
        person
    }
}

/// Numbers that the game keeps about a fight and about what the weapons of a fighter allow.
pub struct Fight {
    pub now: f32,
    /// When the fighter last attacked, was attacked, could do nothing, and lost their weapon.
    attacked_others: f32,
    was_attacked: f32,
    was_helpless: f32,
    was_disarmed: f32,
    pub visibility: f32,
    pub members: u32,
    pub unreachable_distance: f32,
    pub max_range: f32,
    pub optimal: [f32; 2],
    pub extent: f32,
    pub collision_extent: f32,
    pub soon_distance: [f32; 2],
    pub sight: f32,
}

impl Fight {
    fn new(dice: &mut Dice) -> Self {
        // A whole number, so that differences of times are exact.
        let now = dice.below(1_000) as f32;
        Self {
            now,
            attacked_others: now - dice.time(),
            was_attacked: now - dice.time(),
            was_helpless: now - dice.near_limits(&[1.0], 2.5),
            was_disarmed: now - dice.near_limits(&[30.0], 60.0),
            visibility: dice.part(),
            members: dice.below(5),
            unreachable_distance: if dice.chance(0.5) { 0.0 } else { dice.0.between(0.0, 3_000.0) },
            max_range: dice.0.between(0.0, 5_000.0),
            optimal: [dice.0.between(0.0, 3_000.0), dice.0.between(0.0, 4_000.0)],
            extent: dice.0.between(0.0, 300.0),
            collision_extent: dice.0.between(0.0, 500.0),
            soon_distance: [dice.0.between(0.0, 700.0), dice.0.between(0.0, 3_000.0)],
            sight: dice.0.between(0.0, 5_000.0),
        }
    }

    pub fn since_attack(&self) -> f32 {
        self.now - self.attacked_others
    }

    pub fn since_attacked(&self) -> f32 {
        self.now - self.was_attacked
    }

    pub fn since_helpless(&self) -> f32 {
        self.now - self.was_helpless
    }

    pub fn since_disarmed(&self) -> f32 {
        self.now - self.was_disarmed
    }
}

/// A weapon of the game, and what belongs to it.
pub struct Weapon {
    pub gun: Gun,
    /// The form and the changed data, as the game refers to weapons.
    pub instance: [usize; 2],
    _form: Box<Memory<0x300>>,
    _data: Option<Box<Memory<0x140>>>,
    _parts: [Box<Parts>; 2],
}

/// What weapon data points to.
struct Parts {
    shooting: Memory<0x30>,
    aim: Memory<0x60>,
    projectile: Memory<0x100>,
    explosion: Memory<0x130>,
}

/// Where a weapon has its data, which have the same order in what attachments change.
const WEAPON_DATA: usize = 0x198;

fn make_gun(dice: &mut Dice) -> Gun {
    Gun {
        shot_seconds: dice.part(),
        attack_delay: dice.part(),
        speed: dice.part(),
        shots_per_second: dice.near_limits(&[20.0], 40.0),
        capacity: dice.near_limits(&[0.0, 100.0], 300.0) as u16,
        range: dice.0.between(0.0, 3_000.0),
        is_automatic: dice.chance(0.5),
        charges: dice.chance(0.5),
        loads_each_shot: dice.chance(0.3),
        projectiles: dice.below(4) as u8,
        is_continuous: dice.chance(0.3),
        explosion_radius: if dice.chance(0.5) { 0.0 } else { dice.number() },
        aim: dice.chance(0.8).then(|| Aim {
            min_cone: dice.part(),
            sights_cone_factor: dice.part(),
            recoil: dice.0.between(-1.0, 12.0),
            hip_recoil_factor: dice.part(),
        }),
    }
}

/// Writes the data of a gun to `data`, which begins at `base`.
fn write_gun<const SIZE: usize>(gun: &Gun, data: &mut Memory<SIZE>, base: usize, has_shooting: bool) -> Box<Parts> {
    let mut parts = Box::new(Parts {
        shooting: Memory::new(),
        aim: Memory::new(),
        projectile: Memory::new(),
        explosion: Memory::new(),
    });
    parts.shooting.set(0x8, gun.shot_seconds);
    parts.shooting.set(0x2c, gun.projectiles);
    parts.projectile.set(0xc0, u32::from(gun.is_continuous) << 12);
    if gun.explosion_radius != 0.0 {
        parts.explosion.set(0x124, gun.explosion_radius);
        let explosion = parts.explosion.address();
        parts.projectile.set(0xe8, explosion);
    }
    if let Some(aim) = gun.aim {
        parts.aim.set(0x20, aim.min_cone);
        parts.aim.set(0x40, aim.recoil);
        parts.aim.set(0x48, aim.hip_recoil_factor);
        parts.aim.set(0x58, aim.sights_cone_factor);
        data.set(base + 0x88, parts.aim.address());
    }
    // The replaced functions find the projectile and the rate of fire in place of the ammunition and of a sound.
    data.set(base + 0x68, parts.projectile.address());
    data.set(base + 0x10, gun.shots_per_second);
    if has_shooting {
        data.set(base + 0x98, parts.shooting.address());
    }
    data.set(base + 0xc8, gun.speed);
    data.set(base + 0xd0, gun.range);
    data.set(base + 0xd8, gun.attack_delay);
    let flags = u32::from(gun.loads_each_shot) << 3 | u32::from(gun.charges) << 9 | u32::from(gun.is_automatic) << 15;
    data.set(base + 0x110, flags);
    data.set(base + 0x130, gun.capacity);
    parts
}

impl Weapon {
    pub fn new(dice: &mut Dice) -> Self {
        let (plain, changed) = (make_gun(dice), make_gun(dice));
        let (is_changed, plain_shoots, changed_shoots) = (dice.chance(0.6), dice.chance(0.8), dice.chance(0.5));
        let mut form = Box::new(Memory::<0x300>::new());
        form.set(TYPE, WEAPON);
        let plain_parts = write_gun(&plain, &mut *form, WEAPON_DATA, plain_shoots);
        let mut data = Box::new(Memory::<0x140>::new());
        let changed_parts = write_gun(&changed, &mut *data, 0, changed_shoots);

        // How a changed weapon shoots is taken from its form if the changes do not say it.
        let shooting = [(is_changed && changed_shoots, &changed), (plain_shoots, &plain)];
        let shooting = shooting.into_iter().find(|(says_it, _)| *says_it);
        let (shot_seconds, projectiles) = shooting.map_or((0.0, 1), |(_, gun)| (gun.shot_seconds, gun.projectiles));
        let gun = Gun { shot_seconds, projectiles, ..if is_changed { changed } else { plain } };
        let data = is_changed.then_some(data);
        Self {
            gun,
            instance: [form.address(), data.as_ref().map_or(0, |data| data.address())],
            _form: form,
            _data: data,
            _parts: [plain_parts, changed_parts],
        }
    }
}

/// A fighter, their target and all that the game wants to know about them.
pub struct Scene {
    pub fighter: Box<Person>,
    pub target: Box<Person>,
    /// Something else to shoot at, which is no actor.
    pub object: Box<Person>,
    pub target_is_player: bool,
    pub style: CombatStyle,
    /// What the fighter knows of the fight, if there is one.
    pub fight: Option<Fight>,
    pub race_minds_injuries: bool,
    pub attackers: u32,
    /// Whether the fighter has a place around the player, and is there.
    place: Option<Box<Place>>,
    pub weapon: Weapon,
    /// What the fighter holds: for each item the form, the changed data, the slot, its number and more.
    pub items: Vec<Weapon>,
    _equipped: Vec<[usize; 5]>,
    _list: Box<[usize; 3]>,
    _memory: FightMemory,
}

/// A place around a target that is reserved for somebody.
#[repr(C)]
struct Place {
    is_right: bool,
}

/// What an actor and their fight point to.
struct FightMemory {
    _race: Box<Memory<0x1e0>>,
    _style: Box<Memory<0xe8>>,
    _controller: Box<Memory<0x190>>,
    _state: Box<Memory<0xd0>>,
    _inventory: Box<Memory<0x1f8>>,
    _blackboard: Box<f32>,
    _places: Box<usize>,
    _nobody: Box<Person>,
}

/// The number in the handle of the player, and in that of somebody else.
const PLAYER_HANDLE: u32 = 7;
const OTHER_HANDLE: u32 = 8;
const FIGHTER_HANDLE: u32 = 9;
const PLAYER_ID: u32 = 0x14;

fn write_style(style: &CombatStyle) -> Box<Memory<0xe8>> {
    let mut memory = Box::new(Memory::new());
    let CloseMovement {
        circle,
        fallback,
        flank_distance,
        stalk_time,
        charge_distance,
        flip_throw_chance,
        sprint_charge_chance,
        sideswipe_chance,
        disengage_chance,
        most_throw_targets,
        flank_variance,
    } = style.close;
    let close = [circle, fallback, flank_distance, stalk_time, charge_distance];
    let chances = [flip_throw_chance, sprint_charge_chance, sideswipe_chance, disengage_chance];
    let numbers = [
        (0x20, style.general.numbers()),
        (0x50, style.melee.numbers()),
        (0x78, vec![style.accuracy]),
        (0x7c, [&close[..], &chances].concat()),
        (0xa4, vec![flank_variance]),
        (0xa8, style.far.numbers()),
        (0xbc, vec![style.cover_distance]),
        (0xc0, style.flight.numbers()),
    ];
    for (start, numbers) in numbers {
        for (index, number) in numbers.into_iter().enumerate() {
            memory.set(start + 4 * index, number);
        }
    }
    memory.set(0xa0, most_throw_targets);
    memory.set(0xe0, style.flags);
    memory
}

impl Scene {
    /// Makes up a scene with a fighter of this `style`, and tells the game about it.
    pub fn new(game: &mut Game, style: CombatStyle, dice: &mut Dice) -> Self {
        replace_functions(game);
        let (mut fighter, mut target) = (Person::new(dice), Person::new(dice));
        let fight = dice.chance(0.85).then(|| Fight::new(dice));

        let target_is_player = dice.chance(0.6);
        let attackers = dice.below(5);
        let place = dice.chance(0.6).then(|| Box::new(Place { is_right: dice.chance(0.5) }));
        target.actor.set(ATTACKERS, attackers);
        target.actor.set(0x14, PLAYER_ID);
        let health_info = game.actor_value(f4_oracle::stand_ins::value::HEALTH, f4_oracle::stand_ins::Kind::Plain);
        target.answers.health_info = health_info.addr();
        fighter.actor.set(TARGET_HANDLE, if target_is_player { PLAYER_HANDLE } else { OTHER_HANDLE });

        for person in [&mut fighter, &mut target] {
            let moves = dice.below(8) << 14 | dice.below(8) << 25;
            let acts = [0, 0x40, 0x80, 0][dice.below(4) as usize] | dice.below(8) << 11 | dice.below(16) << 14;
            person.actor.set(MOVES, moves);
            person.actor.set(ACTS, acts);
            person.actor.set(0, function_table::<{ 0x790 / 8 + 1 }>(&[(0x790, group as *const c_void)]));
            let movement = [(0x38, speed as *const c_void), (0x100, hovers as *const c_void)];
            person.actor.set(MOVEMENT, function_table::<{ 0x100 / 8 + 1 }>(&movement));
            person.actor.set(VALUES, function_table::<2>(&[(0x8, health as *const c_void)]));
        }

        let race_minds_injuries = dice.chance(0.7);
        let mut race = Box::new(Memory::new());
        race.set(0x1d8, u32::from(race_minds_injuries) << 19);
        fighter.actor.set(RACE, race.address());
        let style_memory = write_style(&style);
        fighter.answers.style = style_memory.address();

        let weapon = Weapon::new(dice);
        let items: Vec<_> = (0..dice.below(3)).map(|_| Weapon::new(dice)).collect();
        let mut equipped: Vec<[usize; 5]> =
            (0..).zip(&items).map(|(n, it)| [it.instance[0], it.instance[1], 0, n, 0]).collect();
        // The game should pass over what is no weapon.
        equipped.push([target.actor.address(), 0, 0, 0, 0]);
        let list = Box::new([equipped.as_ptr().expose_provenance(), equipped.capacity(), equipped.len()]);
        fighter.actor.set(PROCESS, list.as_ptr().expose_provenance());

        let (mut controller, mut state) = (Box::new(Memory::new()), Box::new(Memory::new()));
        let (mut inventory, mut blackboard) = (Box::new(Memory::new()), Box::new(0.0));
        if let Some(fight) = &fight {
            state.set(0x54, [fight.visibility, fight.attacked_others, fight.was_attacked, 0.0, fight.was_helpless]);
            state.set(0x78, fighter.answers.loss);
            state.set(UNREACHABLE, fight.unreachable_distance);
            state.set(MEMBERS + 0x30, fight.members);
            inventory.set(0x1b0, [fight.max_range, fight.optimal[0], fight.optimal[1], fight.extent]);
            inventory.set(0x1c0, [fight.collision_extent, fight.soon_distance[0], fight.soon_distance[1]]);
            inventory.set(0x1dc, fight.sight);
            *blackboard = fight.was_disarmed;
            controller.set(0x48, state.address());
            controller.set(0x50, inventory.address());
            controller.set(0x58, (&raw const *blackboard).expose_provenance());
            fighter.actor.set(CONTROLLER, controller.address());
        }

        let mut object = Person::new(dice);
        object.actor.set(TYPE, FURNITURE);
        let places = Box::new(place.as_ref().map_or(0, |place| (&raw const **place).expose_provenance()));
        let nobody = Person::new(dice);
        let player = if target_is_player { &target } else { &nobody };
        // SAFETY: variables of the game with these types, which only its formulas use here.
        unsafe {
            *game.global::<f32>(0x1_45ac_7a08) = fight.as_ref().map_or(0.0, |fight| fight.now);
            *game.global::<*const Person>(0x1_45aa_4388) = &raw const **player;
            *game.global::<*const Person>(0x1_459d_6fd0) = &raw const **player;
            *game.global::<u32>(0x1_45aa_4390) = PLAYER_HANDLE;
            *game.global::<*const usize>(0x1_45ad_8390) = &raw const *places;
        }
        let memory = FightMemory {
            _race: race,
            _style: style_memory,
            _controller: controller,
            _state: state,
            _inventory: inventory,
            _blackboard: blackboard,
            _places: places,
            _nobody: nobody,
        };
        Self {
            fighter,
            target,
            object,
            target_is_player,
            style,
            fight,
            race_minds_injuries,
            attackers,
            place,
            weapon,
            items,
            _equipped: equipped,
            _list: list,
            _memory: memory,
        }
    }

    /// The word of the actor's state that says how they move, and the one that says what they do.
    fn states(person: &Person) -> [u32; 2] {
        [MOVES, ACTS].map(|offset| {
            let bytes = person.actor.0[offset..offset + 4].try_into().unwrap();
            u32::from_le_bytes(bytes)
        })
    }

    /// How the fighter flies: 0 not at all, 5 on a perch.
    pub fn flying(&self) -> u32 {
        Self::states(&self.fighter)[0] >> 14 & 7
    }

    pub fn is_sneaking(&self) -> bool {
        Self::states(&self.fighter)[1] & 0x3800 == 0x800
    }

    pub fn target_swings(&self) -> bool {
        matches!(Self::states(&self.target)[0] >> 25 & 7, 1 | 2)
    }

    pub fn target_recoils(&self) -> bool {
        Self::states(&self.target)[1] & 0xc0 != 0
    }

    pub fn hold(&self) -> Hold {
        match Self::states(&self.fighter)[1] >> 14 & 0xf {
            _ if self.fighter.answers.is_sitting => Hold::Rested,
            6 | 8 => Hold::Sighted,
            _ => Hold::Hip,
        }
    }

    pub fn injuries(&self) -> Injuries {
        Injuries::new(self.fighter.answers.crippled, self.race_minds_injuries)
    }

    pub fn position(person: &Person) -> [f32; 3] {
        [0, 4, 8].map(|offset| {
            let place = POSITION + offset;
            f32::from_le_bytes(person.actor.0[place..place + 4].try_into().unwrap())
        })
    }

    pub fn shared_target(&self) -> Option<SharedTarget> {
        self.target_is_player.then(|| SharedTarget {
            attackers: self.attackers,
            is_in_view: self.target.answers.sees_point,
            is_out_of_place: self.place.as_ref().is_some_and(|place| !place.is_right),
        })
    }

    pub fn temper(&self, restraint: &Restraint) -> Temper {
        restraint.temper(&self.style.general, self.shared_target())
    }

    /// What the function at `address` says about the fighter, the target and the fighter's weapon.
    pub fn ask(&self, game: &Game, address: usize) -> f32 {
        type Function = unsafe extern "win64" fn(*const Person, *const Person, *const [usize; 2]) -> f32;
        // SAFETY: the functions in these tests take the first of these arguments, and ignore the others. What they read
        // of the objects is there, and what they ask about them is answered by the functions of this module.
        unsafe {
            game.function::<Function>(address)(&raw const *self.fighter, &raw const *self.target, &self.weapon.instance)
        }
    }

    /// Like [`Self::ask`], for functions about a `weapon` that the fighter has in hand number `hand`.
    pub fn ask_weapon(&self, game: &Game, address: usize, weapon: &Weapon, hand: usize) -> f32 {
        type Function = unsafe extern "win64" fn(*const Person, *const [usize; 2], usize) -> f32;
        // SAFETY: as in `ask`.
        unsafe { game.function::<Function>(address)(&raw const *self.fighter, &weapon.instance, hand) }
    }

    /// Like [`Self::ask`], for functions that write two distances and get the `last` argument before or after the place
    /// for them.
    pub fn ask_range(&self, game: &Game, address: usize, place: Option<[f32; 3]>) -> [f32; 2] {
        let mut range = [0.0; 2];
        // SAFETY: as in `ask`. The functions about a place take it instead of the target.
        unsafe {
            if let Some(place) = place {
                type Function = unsafe extern "win64" fn(*const Person, &[f32; 3], &mut [f32; 2]);
                game.function::<Function>(address)(&raw const *self.fighter, &place, &mut range);
            } else {
                type Function = unsafe extern "win64" fn(*const Person, *const Person, &mut [f32; 2]);
                game.function::<Function>(address)(&raw const *self.fighter, &raw const *self.target, &mut range);
            }
        }
        range
    }
}

/// Where the state of a fight has what only replaced functions read.
const UNREACHABLE: usize = 0xc0;
/// Where the group begins that [`group`] finds: in front of the state's other made-up numbers.
const MEMBERS: usize = 0x94;

/// A table of virtual functions with these at their places, and nothing else. It is never freed.
fn function_table<const LENGTH: usize>(functions: &[(usize, *const c_void)]) -> usize {
    use std::{collections::HashMap, sync::Mutex};
    static TABLES: Mutex<Option<HashMap<usize, usize>>> = Mutex::new(None);

    let mut tables = TABLES.lock().unwrap();
    *tables.get_or_insert_default().entry(LENGTH).or_insert_with(|| {
        let mut table = vec![unexpected as *const c_void; LENGTH];
        for &(offset, function) in functions {
            table[offset / 8] = function;
        }
        Box::leak(table.into_boxed_slice()).as_ptr().expose_provenance()
    })
}

extern "win64" fn unexpected() {
    panic!("the game called a function of an actor that the scene does not have");
}

/// The group of a fighter, of which the game only reads how many there are.
extern "win64" fn group(person: &Person) -> usize {
    let word = |bytes: &[u8]| usize::from_le_bytes(bytes.try_into().unwrap());
    let controller = ptr::with_exposed_provenance::<[usize; 10]>(word(&person.actor.0[CONTROLLER..CONTROLLER + 8]));
    // SAFETY: the game asks only for somebody with a controller, whose state is at this place.
    unsafe { (*controller)[0x48 / 8] + MEMBERS }
}

/// The person whose part at `offset` the game has.
///
/// # Safety
///
/// `part` must be that part of a [`Person`].
unsafe fn owner<'a>(part: *const u8, offset: usize) -> &'a Person {
    // SAFETY: the caller vouches for it.
    unsafe { &*part.byte_sub(offset).cast::<Person>() }
}

extern "win64" fn speed(movement: *const u8) -> f32 {
    // SAFETY: the table with this function is at that place of a person. So it is for the next ones.
    unsafe { owner(movement, MOVEMENT) }.answers.speed
}

extern "win64" fn hovers(movement: *const u8) -> bool {
    // SAFETY: see `speed`.
    unsafe { owner(movement, MOVEMENT) }.answers.hovers
}

extern "win64" fn can_strafe(movement: *const u8) -> bool {
    // SAFETY: the game gives the movement of the fighter.
    unsafe { owner(movement, MOVEMENT) }.answers.can_strafe
}

extern "win64" fn health(values: *const u8, info: usize) -> f32 {
    // SAFETY: see `speed`.
    let answers = unsafe { &owner(values, VALUES).answers };
    assert_eq!(info, answers.health_info, "the game asks about another value than health");
    answers.health
}

macro_rules! answers {
    ($($function:ident: $type:ty),* $(,)?) => {$(
        extern "win64" fn $function(person: &Person) -> $type {
            person.answers.$function
        }
    )*};
}
answers! {
    style: usize,
    radius: f32,
    width: f32,
    height: f32,
    model_ground_size: f32,
    model_height: f32,
    extents: f32,
    reach: f32,
    damage_per_second: f32,
    detection_range: f32,
    distance_squared: f32,
    distance_to_point_squared: f32,
    crippled: u32,
    is_helpless: bool,
    is_unarmed: bool,
    uses_magic: bool,
    is_blocking: bool,
    is_attacking: bool,
    is_power_attacking: bool,
    strikes: bool,
    can_move: bool,
    is_mounted_in_air: bool,
    is_sitting: bool,
}

extern "win64" fn sees_point(person: &Person, _point: usize, cone: f32) -> bool {
    person.answers.cone.set(cone);
    person.answers.sees_point
}

extern "win64" fn handle<'a>(to: &'a mut u32, _person: &Person) -> &'a u32 {
    *to = FIGHTER_HANDLE;
    to
}

extern "win64" fn reserved_place(places: &usize, target: u32, owner: &u32) -> usize {
    assert_eq!((target, *owner), (PLAYER_ID, FIGHTER_HANDLE));
    *places
}

extern "win64" fn is_right_place(place: &Place) -> bool {
    place.is_right
}

extern "win64" fn recent_damage(state: &[f32; 0x1f]) -> f32 {
    state[0x78 / 4]
}

/// The part of health that `damage` is. The scene has that part in place of the damage.
extern "win64" fn part_of_health(_person: &Person, damage: f32) -> f32 {
    damage
}

extern "win64" fn unreachable_distance(state: &[f32; UNREACHABLE / 4 + 1]) -> f32 {
    state[UNREACHABLE / 4]
}

extern "win64" fn time_from_blackboard<'a>(blackboard: &f32, to: &'a mut f32) -> &'a f32 {
    *to = *blackboard;
    to
}

extern "win64" fn shield<'a>(person: &Person, to: &'a mut [usize; 2]) -> &'a [usize; 2] {
    *to = [usize::from(person.answers.has_shield), 0];
    to
}

extern "win64" fn soon(person: &Person, time: f32, to: &mut [f32; 3]) {
    person.answers.look_ahead.set(time);
    *to = person.answers.soon;
}

extern "win64" fn aim_angles(person: &Person, left: &mut f32, right: &mut f32) -> bool {
    if let Some(angles) = person.answers.aim_angles {
        [*left, *right] = angles;
    }
    person.answers.aim_angles.is_some()
}

extern "win64" fn bullets(person: &Person, hand: u32) -> u32 {
    person.answers.bullets[hand as usize]
}

/// The projectile, which the scene has in place of the ammunition.
extern "win64" fn projectile(_weapon: usize, ammunition: usize) -> usize {
    ammunition
}

extern "win64" fn shots_per_second(form: *const u8, data: *const u8) -> f32 {
    let data = if data.is_null() { form.wrapping_add(WEAPON_DATA) } else { data };
    // SAFETY: `write_gun` put it there.
    unsafe { *data.add(0x10).cast() }
}

extern "win64" fn no_lock(_process: usize) -> usize {
    0
}

extern "win64" fn equipped(process: usize) -> usize {
    process
}

fn replace_functions(game: &mut Game) {
    let functions: [(usize, *const c_void); 39] = [
        (0x1_40df_cb30, style as _),
        (0x1_40da_b700, sees_point as _),
        (0x1_4002_33e0, handle as _),
        (0x1_4109_5ce0, reserved_place as _),
        (0x1_4109_2220, is_right_place as _),
        (0x1_410b_74a0, is_helpless as _),
        (0x1_410b_82a0, reach as _),
        (0x1_410b_8320, reach as _),
        (0x1_410b_83a0, reach as _),
        (0x1_410b_1da0, is_unarmed as _),
        (0x1_410b_1ef0, uses_magic as _),
        (0x1_40d8_64d0, radius as _),
        (0x1_40d8_6590, width as _),
        (0x1_40d8_66a0, height as _),
        (0x1_4040_83b0, model_ground_size as _),
        (0x1_4040_83d0, model_height as _),
        (0x1_40df_e680, damage_per_second as _),
        (0x1_4108_e370, recent_damage as _),
        (0x1_40d7_a310, part_of_health as _),
        (0x1_4108_e920, unreachable_distance as _),
        (0x1_4088_a390, time_from_blackboard as _),
        (0x1_40da_c090, detection_range as _),
        (0x1_40d8_9c60, can_move as _),
        (0x1_40db_4f80, is_mounted_in_air as _),
        (0x1_40db_86a0, is_blocking as _),
        (0x1_410b_04d0, strikes as _),
        (0x1_40e0_0bc0, is_power_attacking as _),
        (0x1_40e0_0a20, is_attacking as _),
        (0x1_40e0_0200, shield as _),
        (0x1_410b_2710, soon as _),
        (0x1_410b_6a90, distance_squared as _),
        (0x1_410b_6b10, distance_to_point_squared as _),
        (0x1_410a_e940, extents as _),
        (0x1_424c_ba60, can_strafe as _),
        (0x1_40db_76c0, aim_angles as _),
        (0x1_40d7_9b00, is_sitting as _),
        (0x1_40d8_ea40, bullets as _),
        (0x1_4066_1790, crippled as _),
        (0x1_4034_c870, projectile as _),
    ];
    let weapons: [(usize, *const c_void); 3] =
        [(0x1_4034_d0b0, shots_per_second as _), (0x1_40e7_ace0, no_lock as _), (0x1_40e7_ad00, equipped as _)];
    for (address, function) in functions.into_iter().chain(weapons) {
        // SAFETY: each takes the first arguments of the original, ignores the others, and gives back the same type.
        unsafe { game.replace(address, function) };
    }
}
