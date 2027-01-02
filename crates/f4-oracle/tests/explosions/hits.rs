//! Hits of all kinds between two people who are in any situation.

use std::ffi::c_void;

use f4_ai::values::Known;
use f4_core::{formulas::difficulty::Difficulty, random::Random};
use f4_forms::{Any, Link, explosion::Explosion, person::Attack};
use f4_gameplay::hit::{
    Aggressor, Awareness, Blast, Blow, Bout, Collision, Command, GroupAwareness, Hit, Marks, Meeting, Rules, Shield,
    Shot, Target, Touch, Touched, Trap, Vats, strength::crippled_arms,
};
use f4_oracle::{
    game::{Game, game},
    numbers::same,
};
use glam::Vec3;

use super::{
    Address, Changes, call, one_of,
    people::{self, AGGRESSOR, Ours, SCENE, SOURCE, Scene, Seen, TARGET, body_key, key},
    read, rounds,
    weapons::{Arsenal, Body, Weapon},
    write, zeros,
};

/// Where `HitData` has its fields.
mod at {
    pub const NORMAL: usize = 0x10;
    pub const VELOCITY: usize = 0x20;
    pub const BODY: usize = 0x30;
    pub const AGGRESSOR: usize = 0x40;
    pub const TARGET: usize = 0x44;
    pub const SOURCE: usize = 0x48;
    pub const ATTACK: usize = 0x50;
    pub const WEAPON: usize = 0x58;
    pub const CRITICAL_EFFECT: usize = 0x68;
    pub const EFFECT: usize = 0x70;
    pub const COMMAND: usize = 0x78;
    pub const AMMO: usize = 0x80;
    pub const KINDS: usize = 0x88;
    pub const HEALTH: usize = 0x90;
    pub const STAGGER: usize = 0xac;
    pub const SNEAK: usize = 0xb0;
    pub const BONUS: usize = 0xb4;
    pub const PUSH: usize = 0xb8;
    pub const REFLECTED: usize = 0xbc;
    pub const CRITICAL: usize = 0xc0;
    pub const MARKS: usize = 0xc4;
    pub const PLACE_OF_WEAPON: usize = 0xc8;
    pub const MATERIAL: usize = 0xcc;
    pub const LIMB: usize = 0xd0;
}

/// Chance for the situations, apart from that of the game.
struct Dice(Random);

impl Dice {
    fn is(&mut self, one_in: u32) -> bool {
        self.0.below(one_in) == 0
    }

    fn of<T: Copy>(&mut self, things: &[T]) -> T {
        things[self.0.below(things.len() as u32) as usize]
    }

    /// A place whose numbers have few digits, so that distances are the same in any order of adding.
    fn place(&mut self) -> Vec3 {
        Vec3::from_array([(); 3].map(|()| self.0.integer_between(-1_000, 1_000) as f32 * 2.0))
    }

    fn number(&mut self) -> f32 {
        let any = self.0.between(0.0, 200.0);
        self.of(&[any, any, 0.0, 1.0, 25.0])
    }
}

/// What both have for one situation.
struct Situation {
    arsenal: &'static Arsenal,
    people: [Address; 2],
    projectile: Address,
    /// The game's record of the hit.
    hit: Address,
    command: Address,
    body: Option<Body>,
    weapon: Option<Weapon>,
    ammo: Option<&'static f4_forms::equipment::Ammo>,
    rules: Rules,
    seed: u32,
    vats: Vats,
    vats_target: bool,
    _changes: Changes,
}

impl Situation {
    fn new(game: &mut Game) -> Self {
        let arsenal = Arsenal::of(game);
        let (people, _changes) = people::prepare(game);
        Self {
            people,
            _changes,
            projectile: people::make_projectile(),
            hit: zeros(0xe0),
            command: zeros(0x200),
            body: None,
            weapon: None,
            ammo: None,
            rules: Rules::default(),
            seed: 0,
            vats: Vats::Off,
            vats_target: false,
            arsenal,
        }
    }

    /// Makes up another situation.
    fn change(&mut self, game: &Game, dice: &mut Dice) {
        self.seed = dice.0.number();
        self.rules = game.settings(if dice.is(4) { 0 } else { dice.0.number() });
        let forms = &self.arsenal.loaded.forms;
        let weapon = |dice: &mut Dice| dice.of(&self.arsenal.weapons);
        self.weapon = (!dice.is(8)).then(|| weapon(dice));
        self.body = (!dice.is(10)).then(|| dice.of(&self.arsenal.bodies));
        let ammo = (!dice.is(4)).then(|| {
            let all: Vec<_> = forms.ammo.iter().collect();
            dice.of(&all)
        });
        self.ammo = ammo.map(|form| &form.data);
        let unarmed = (!dice.is(10)).then(|| weapon(dice));
        let held = (!dice.is(10)).then(|| weapon(dice));
        let spells: Vec<_> = forms.spells.iter().map(|form| form.id).collect();
        let attack = (!dice.is(3)).then(|| Attack {
            damage_factor: dice.of(&[0.0, 0.5, 1.0, 3.0]),
            spell: (!dice.is(3)).then(|| Link::<Any>::new(dice.of(&spells))),
            flags: dice.0.number(),
            stagger: dice.0.integer_between(-2, 6),
            ..Attack::default()
        });
        let shield = |dice: &mut Dice| Shield { rating: dice.0.below(200) as u16, stagger: dice.0.below(5) };
        let is_player = [dice.is(2), dice.is(2)];
        let mut aggressor = (!dice.is(12)).then(|| Aggressor {
            key: key(AGGRESSOR),
            is_player: is_player[0],
            level: dice.0.integer_between(1, 8),
            place: dice.place(),
            is_bashing: dice.is(5),
            is_sneaking: dice.is(2),
            is_harmless: dice.is(12),
            attack,
            unarmed: unarmed.map(|weapon| weapon.ours),
            shield: dice.is(3).then(|| shield(dice)),
            ammo: self.ammo,
            weapon_condition: dice.0.between(0.0, 2.0),
            crippled_arms: 0,
        });
        let has_weapon = dice.is(2);
        let seconds_in_fight = dice.is(2).then(|| dice.of(&[0.0, 0.2, 0.25, 1.0, 30.0]));
        let target = (!dice.is(12)).then(|| Target {
            key: key(TARGET),
            is_player: !is_player[0] && is_player[1],
            level: dice.0.integer_between(1, 8),
            place: dice.place(),
            height: dice.0.between(10.0, 150.0),
            is_processed: !dice.is(12),
            is_dead: dice.is(10),
            is_bleeding_out: dice.is(6),
            is_invulnerable: dice.is(12),
            is_in_kill_move: dice.is(8),
            is_striking: dice.is(3),
            is_blocking: dice.is(2),
            cannot_block: dice.is(5),
            shield: dice.is(3).then(|| shield(dice)),
            weapon_stagger: held.map(|held| held.ours.stats.stagger),
            has_weapon,
            is_weapon_drawn: dice.is(2),
            body: self.body.map(|body| body.ours),
            awareness: Awareness {
                seconds_in_fight,
                group: (!dice.is(3)).then(|| GroupAwareness { has_targets: dice.is(2), has_seen_any: dice.is(2) }),
            },
        });
        self.vats = dice.of(&[Vats::Off, Vats::Off, Vats::Choosing, Vats::Running]);
        self.vats_target = dice.is(2);

        let loaded = self.arsenal.loaded;
        let attack = attack.map_or(0, |attack| {
            people::write_attack(&attack, attack.spell.map_or(0, |spell| loaded.address(spell.id)))
        });
        let there = |is_there: bool, object| if is_there { object } else { 0 };
        let objects =
            [0, there(aggressor.is_some(), self.people[0]), there(target.is_some(), self.people[1]), self.projectile];
        let counts_arms = dice.is(2);
        if let Some((aggressor, body)) = aggressor.as_mut().zip(self.body).filter(|_| counts_arms) {
            let now = |value| people::value(self.seed, AGGRESSOR, value);
            let feels_nothing = now(Known::IgnoreCrippledLimbs.link()) != 0.0;
            aggressor.crippled_arms = crippled_arms(body.ours, |value| now(value) <= 0.0 && !feels_nothing);
        }
        self.write_people(game, counts_arms, aggressor.as_ref(), target.as_ref(), dice);
        SCENE.set(Scene {
            seed: self.seed,
            aggressor,
            target,
            unarmed,
            held,
            weapon: self.weapon,
            ammo: ammo.map_or(0, |ammo| loaded.address(ammo.id)),
            objects,
            attack,
            body: self.body.map_or(0, |body| body.theirs),
            stands: !dice.is(8),
            is_menu_open: self.vats == Vats::Choosing,
            difficulty: dice.0.integer_between(0, 7),
            ..Scene::default()
        });
    }

    /// Writes into the two what the game does not ask for, but looks at.
    fn write_people(
        &self,
        game: &Game,
        counts_arms: bool,
        aggressor: Option<&Aggressor<'_>>,
        target: Option<&Target<'_>>,
        dice: &mut Dice,
    ) {
        const PLACE: usize = 0xd0;
        const STATE: usize = 0x130;
        const FLAGS: usize = 0x2d0;
        const PROCESS: usize = 0x300;
        const CONTROLLER: usize = 0x328;
        const RACE: usize = 0x418;
        const COUNTS_ARMS: u32 = 1 << 19;
        thread_local!(static OTHERS: [Address; 3] = [(); 3].map(|()| zeros(0x400)));
        let [process, controller, race] = OTHERS.with(|&others| others);
        let [attacking, attacked] = self.people;
        let player = if target.is_some_and(|target| target.is_player) {
            attacked
        } else if aggressor.is_some_and(|aggressor| aggressor.is_player) {
            attacking
        } else {
            people::somebody_else()
        };
        people::set_player(game, player);
        let vats: Address = read(people::VATS, 0);
        write(vats, 0x40, u32::from(self.vats == Vats::Running));
        write(vats, 0x90, if self.vats_target { attacked } else { 0 });
        if let Some(aggressor) = aggressor {
            write(attacking, PLACE, aggressor.place.extend(0.0).to_array());
            write(attacking, PROCESS, process);
            write(attacking, RACE, race);
            write(race, 0x1d8, if counts_arms { COUNTS_ARMS } else { 0 });
        }
        if let Some(target) = target {
            const BLEEDING: u32 = 8 << 17;
            const CANNOT_BLOCK: u32 = 1 << 31;
            let striking = if target.is_striking { dice.of(&[1, 2]) } else { dice.of(&[0, 3, 4]) };
            let life = if target.is_bleeding_out { BLEEDING } else { 0 };
            let drawn: u32 = if target.is_weapon_drawn { dice.of(&[3, 4, 5]) } else { dice.of(&[0, 1, 2]) };
            write(attacked, PLACE, target.place.extend(0.0).to_array());
            write(attacked, STATE, [life | striking << 25, drawn << 1]);
            write(attacked, FLAGS, if target.cannot_block { CANNOT_BLOCK } else { 0 });
            write(attacked, PROCESS, if target.is_processed { process } else { 0 });
            write(attacked, CONTROLLER, target.awareness.seconds_in_fight.map_or(0, |_| controller));
            write(controller, 0x88, -target.awareness.seconds_in_fight.unwrap_or(0.0));
            write(people::TIME, 0, 0.0_f32);
        }
    }

    /// Lets ours do something, with the random numbers that the game gets too.
    fn ours<R>(&self, seed: u32, action: impl FnOnce(&mut Bout<'static, '_, Ours>) -> R) -> (R, Vec<Seen>, u32) {
        let (aggressor, target, difficulty) =
            SCENE.with_borrow(|scene| (scene.aggressor.clone(), scene.target.clone(), scene.difficulty));
        let mut random = Random::new(seed);
        let result = action(&mut Bout {
            forms: &self.arsenal.loaded.forms,
            rules: &self.rules,
            difficulty: DIFFICULTIES[difficulty as usize],
            vats: self.vats,
            vats_target: self.vats_target.then(|| key(TARGET)),
            aggressor: aggressor.as_ref(),
            target: target.as_ref(),
            fighters: &mut Ours,
            random: &mut random,
        });
        (result, take_seen(), random.number())
    }

    /// Empties the game's record and gives it these marks.
    fn begin(&self, game: &Game, marks: Marks, bonus: f32) {
        call!(game, 0x1_40fb_de20, fn(Address) -> Address, self.hit);
        write(self.hit, 0, [0_u128; 3]);
        for (place, value) in [(at::AGGRESSOR, 0_u32), (at::SOURCE, 0), (at::MARKS, marks.bits())] {
            write(self.hit, place, value);
        }
        write(self.hit, 0xa0, 0.0_f32);
        write(self.hit, at::REFLECTED, 0.0_f32);
        write(self.hit, at::BONUS, bonus);
    }

    /// The command of V.A.T.S. as the game has it. Nobody frees it.
    fn write_command(&self, command: &Command, action: u32) {
        let place = self.command;
        write(place, 0, 1_000_u32);
        write(place, 0x4, action);
        write(place, 0x8, TARGET);
        write(place, 0xc, command.limb.map_or(-1, i32::from));
        write(place, 0x118, command.damage_factor);
        write(place, 0x11c, command.loaded);
        write(place, 0x120, command.shots);
        write(place, 0x121, if command.hits { 0x80_u8 } else { 0 });
        write(place, 0x122, u8::from(command.is_critical) << 1 | u8::from(command.is_surprise) << 5);
    }

    fn compare(&self, game: &Game, what: &str, ours: &(Hit<'_>, Vec<Seen>, u32), seed: u32) {
        /// Where the game has its random numbers.
        const GENERATOR: Address = 0x1_4384_4430;
        let theirs = take_seen();
        let left = call!(game, 0x1_41b1_3390, fn(Address) -> u32, GENERATOR);
        let (hit, seen, number) = ours;
        let context = || format!("{what} {seed}: {}", brief());
        assert_eq!(*seen, theirs, "what was asked, {}", context());
        let mut fields = self.fields();
        if SCENE.with_borrow(|scene| scene.has_no_way) {
            // The original leaves what was on its stack.
            fields.touch[1] = hit.touch.normal;
        }
        let mine = Fields::of(hit, self.arsenal);
        assert!(mine.same(&fields), "ours {mine:?}\ntheirs {fields:?}\n{}", context());
        assert_eq!(*number, left, "random numbers, {}", context());
    }

    fn fields(&self) -> Fields {
        let id = |place| people::id(read(self.hit, place)).map_or(0, |id| id.0);
        let kinds: Address = read(self.hit, at::KINDS);
        let kinds = if kinds == 0 {
            Vec::new()
        } else {
            let items: Address = read(kinds, 0);
            (0..read::<u32>(kinds, 0x10) as usize)
                .map(|index| (people::id(read(items, index * 16)).unwrap().0, read(items, index * 16 + 8)))
                .collect()
        };
        let vector = |place| Vec3::from_array(read(self.hit, place));
        Fields {
            who: [at::AGGRESSOR, at::TARGET, at::SOURCE].map(|place| read(self.hit, place)),
            links: [at::WEAPON, at::CRITICAL_EFFECT, at::EFFECT, at::AMMO].map(id),
            instance: read::<Address>(self.hit, at::WEAPON + 8) != 0,
            has_attack: read::<Address>(self.hit, at::ATTACK) != 0,
            has_body: read::<Address>(self.hit, at::BODY) != 0,
            kinds,
            damage: [0, 1, 2, 3, 4, 5, 6].map(|index| read(self.hit, at::HEALTH + index * 4)),
            others: [at::SNEAK, at::BONUS, at::PUSH, at::REFLECTED, at::CRITICAL].map(|place| read(self.hit, place)),
            stagger: read(self.hit, at::STAGGER),
            marks: Marks::from_bits_retain(read(self.hit, at::MARKS)),
            place_of_weapon: read(self.hit, at::PLACE_OF_WEAPON),
            material: read(self.hit, at::MATERIAL),
            limb: read(self.hit, at::LIMB),
            touch: [vector(0), vector(at::NORMAL), vector(at::VELOCITY)],
        }
    }

    /// Lets the game forget what it holds on to.
    fn end(&self, game: &Game) {
        write(self.hit, at::COMMAND, 0_usize);
        call!(game, 0x1_40fb_def0, fn(Address), self.hit);
    }
}

const DIFFICULTIES: [Difficulty; 7] = [
    Difficulty::VeryEasy,
    Difficulty::Easy,
    Difficulty::Normal,
    Difficulty::Hard,
    Difficulty::VeryHard,
    Difficulty::Survival,
    Difficulty::TrueSurvival,
];

fn take_seen() -> Vec<Seen> {
    SCENE.with_borrow_mut(|scene| std::mem::take(&mut scene.seen))
}

/// The two, without all that their weapons and bodies are.
fn brief() -> String {
    SCENE.with_borrow(|scene| {
        let aggressor = scene.aggressor.clone().map(|who| Aggressor { unarmed: None, ammo: None, ..who });
        let target = scene.target.clone().map(|who| Target { body: None, ..who });
        format!("{aggressor:?}\n{target:?}")
    })
}

/// A hit as plain numbers.
#[derive(Debug)]
struct Fields {
    who: [u32; 3],
    links: [u32; 4],
    instance: bool,
    has_attack: bool,
    has_body: bool,
    kinds: Vec<(u32, f32)>,
    /// Health, all of it, the physical part, the limb, the part blocked, and what was held off.
    damage: [f32; 7],
    others: [f32; 5],
    stagger: u32,
    marks: Marks,
    place_of_weapon: i32,
    material: u32,
    limb: i32,
    touch: [Vec3; 3],
}

impl Fields {
    fn of(hit: &Hit<'_>, arsenal: &Arsenal) -> Self {
        let number = |key| [AGGRESSOR, TARGET, SOURCE].into_iter().find(|&number| Some(people::key(number)) == key);
        let weapon = hit.weapon.map(|weapon| std::ptr::from_ref(weapon));
        let forms = &arsenal.loaded.forms;
        let ammo = hit.ammo.map(|ammo| forms.ammo.iter().find(|form| std::ptr::eq(&form.data, ammo)).unwrap().id.0);
        Self {
            who: [hit.aggressor, hit.target, hit.source].map(|key| number(key).unwrap_or(0)),
            links: [
                hit.weapon.map_or(0, |weapon| weapon.form.id.0),
                hit.critical_effect.map_or(0, |effect| effect.id.0),
                hit.effect.map_or(0, |effect| effect.id.0),
                ammo.unwrap_or(0),
            ],
            instance: weapon.is_some_and(|weapon| {
                arsenal.weapons.iter().any(|made| std::ptr::eq(made.ours, weapon.cast()) && made.instance != 0)
            }),
            has_attack: hit.attack.is_some(),
            has_body: hit.touch.body.is_some(),
            kinds: hit.kinds.iter().map(|&(kind, damage)| (kind.id.0, damage)).collect(),
            damage: [
                hit.health,
                hit.total,
                hit.physical,
                hit.limb_damage,
                hit.part_blocked,
                hit.physical_held_off,
                hit.kinds_held_off,
            ],
            others: [hit.sneak_factor, hit.bonus_factor, hit.push, hit.reflected, hit.critical_factor],
            stagger: hit.stagger,
            marks: hit.marks,
            place_of_weapon: hit.equip_index.map_or(-1, |index| index as i32),
            material: hit.material,
            limb: hit.limb.map_or(-1, i32::from),
            touch: [hit.touch.place, hit.touch.normal, hit.touch.velocity],
        }
    }

    fn same(&self, other: &Self) -> bool {
        /// Places and directions are worked out in another order of steps, which changes their last bits.
        const TOLERANCE: f32 = 1e-5;
        let near = |a: Vec3, b: Vec3| a.distance(b) <= TOLERANCE * a.length().max(1.0);
        let all = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(&a, &b)| same(a, b));
        let whole = |fields: &Self| {
            (
                (fields.who, fields.links, fields.instance, fields.has_attack, fields.has_body),
                (fields.stagger, fields.marks, fields.place_of_weapon, fields.material, fields.limb),
                fields.kinds.iter().map(|&(kind, damage)| (kind, damage.to_bits())).collect::<Vec<_>>(),
            )
        };
        whole(self) == whole(other)
            && all(&self.damage, &other.damage)
            && all(&self.others, &other.others)
            && self.touch.iter().zip(other.touch).all(|(&a, b)| near(a, b))
    }
}

fn some_command(dice: &mut Dice) -> (Command, u32) {
    let action = dice.0.below(6);
    let limb = dice.0.below(28).checked_sub(2).map(|limb| limb as u8);
    let command = Command {
        limb: limb.filter(|_| !dice.is(4)),
        is_melee: action <= 2,
        hits: !dice.is(4),
        is_critical: dice.is(3),
        is_surprise: dice.is(3),
        damage_factor: dice.of(&[0.5, 1.0, 1.25]),
        loaded: dice.0.below(6),
        shots: dice.0.below(4) as u8,
    };
    (command, action)
}

/// Blows and shots that are there at once, also with a command from V.A.T.S., some of them only predicted.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn blows_do_the_same() {
    let mut game = game();
    let mut situation = Situation::new(&mut game);
    let mut dice = Dice(Random::new(1));
    for round in 0..rounds(40_000) {
        situation.change(&game, &mut dice);
        let marks = dice.of(&[
            Marks::empty(),
            Marks::empty(),
            Marks::NO_CHANCE,
            Marks::PREDICTED,
            Marks::ESTIMATE,
            Marks::PREDICTED | Marks::NO_CHANCE,
        ]);
        let bonus = dice.of(&[1.0, 1.0, 1.5]);
        let (is_melee, equip_index) = (dice.is(2), dice.0.below(3));
        let command = dice.is(3).then(|| some_command(&mut dice));
        let is_planned_shot = command.is_some_and(|(command, _)| !command.is_melee);
        SCENE.with_borrow_mut(|scene| scene.has_no_way = is_planned_shot || scene.aggressor.is_none());
        let weapon = situation.weapon;
        let seed = dice.0.number();
        let ours = situation.ours(seed, |bout| {
            let hit = Hit { bonus_factor: bonus, ..Hit::marked(marks) };
            let blow = Blow {
                weapon: weapon.map(|weapon| weapon.ours),
                equip_index: Some(equip_index),
                is_melee,
                command: command.map(|(command, _)| command),
            };
            bout.blow(hit, &blow)
        });
        situation.begin(&game, marks, bonus);
        if let Some((command, action)) = command {
            situation.write_command(&command, action);
            write(situation.hit, at::COMMAND, situation.command);
        }
        let [aggressor, target] = there();
        let thing = weapon.map_or([0, 0], |weapon| [weapon.form, weapon.instance]);
        game.random(seed);
        call!(
            game,
            0x1_40fb_e300,
            fn(Address, Address, Address, &[Address; 2], u32, bool),
            situation.hit,
            aggressor,
            target,
            &thing,
            equip_index,
            is_melee
        );
        situation.compare(&game, "blow", &ours, round);
        situation.end(&game);
    }
}

/// The two in the game, or nothing for who is not there.
fn there() -> [Address; 2] {
    SCENE.with_borrow(|scene| [scene.objects[AGGRESSOR as usize], scene.objects[TARGET as usize]])
}

/// Bullets, missiles and all else that flies.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn shots_do_the_same() {
    /// Places of a projectile.
    const DIRECTION: usize = 0x180;
    const AIMED_LIMB: usize = 0x200;
    const POWER: usize = 0x218;
    const DAMAGE: usize = 0x228;
    const WEAPON: usize = 0x238;
    const AMMO: usize = 0x248;
    const PLACE_OF_WEAPON: usize = 0x250;
    const FLAGS: usize = 0x260;

    let mut game = game();
    let mut situation = Situation::new(&mut game);
    let mut dice = Dice(Random::new(2));
    let impact = zeros(0x60);
    for round in 0..rounds(30_000) {
        situation.change(&game, &mut dice);
        let limb = |dice: &mut Dice| dice.0.below(28).checked_sub(2).map(|limb| limb as u8);
        let touched =
            (!dice.is(5)).then(|| Touched { place: dice.place(), limb: limb(&mut dice), body: Some(body_key(1)) });
        let (ammo, ammo_address) = (situation.ammo, SCENE.with_borrow(|scene| scene.ammo));
        let weapon = situation.weapon;
        let shot = Shot {
            source: key(SOURCE),
            weapon: weapon.map(|weapon| weapon.ours),
            equip_index: Some(dice.0.below(3)),
            ammo,
            damage: dice.number(),
            power: dice.of(&[1.0, 0.5, 0.125, 0.0, -1.0]),
            distance: Some(dice.number() * 20.0),
            is_critical: dice.is(6),
            is_ricochet: dice.is(6),
            met_shield: dice.is(5),
            meeting: Meeting {
                direction: dice.place() * 0.001,
                aimed_limb: limb(&mut dice).filter(|limb| limb % 2 == 0),
                touched,
            },
        };
        write(impact, 0, touched.map_or([0.0; 3], |touched| touched.place.to_array()));
        write(impact, 0x28, people::counted_body());
        write(impact, 0x38, touched.and_then(|touched| touched.limb).map_or(-1, i32::from));
        let projectile = situation.projectile;
        write(projectile, DIRECTION, shot.meeting.direction.to_array());
        write(projectile, AIMED_LIMB, shot.meeting.aimed_limb.map_or(-1, i32::from));
        write(projectile, POWER, shot.power);
        write(projectile, DAMAGE, shot.damage);
        write(projectile, WEAPON, weapon.map_or([0, 0], |weapon| [weapon.form, weapon.instance]));
        write(projectile, AMMO, ammo_address);
        write(projectile, PLACE_OF_WEAPON, shot.equip_index.unwrap());
        let flags =
            u64::from(shot.is_critical) << 24 | u64::from(shot.met_shield) << 27 | u64::from(shot.is_ricochet) << 36;
        write(projectile, FLAGS, flags);
        SCENE.with_borrow_mut(|scene| {
            scene.impact = if touched.is_some() { impact } else { 0 };
            scene.distance = shot.distance.unwrap();
        });
        let seed = dice.0.number();
        let ours = situation.ours(seed, |bout| bout.shot(Hit::default(), &shot));
        situation.begin(&game, Marks::empty(), 1.0);
        let [aggressor, target] = there();
        game.random(seed);
        call!(
            game,
            0x1_40fb_ea70,
            fn(Address, Address, Address, Address),
            situation.hit,
            aggressor,
            target,
            projectile
        );
        situation.compare(&game, "shot", &ours, round);
        situation.end(&game);
    }
}

/// Explosions of the owner's plugins that reach somebody.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn explosions_hurt_the_same() {
    let mut game = game();
    let mut situation = Situation::new(&mut game);
    let mut dice = Dice(Random::new(3));
    let loaded = situation.arsenal.loaded;
    let explosions: Vec<_> = loaded.forms.explosions.iter().collect();
    for round in 0..rounds(20_000) {
        situation.change(&game, &mut dice);
        let explosion: &f4_forms::Form<Explosion> = dice.of(&explosions);
        let weapon = situation.weapon;
        let marks = dice.of(&[Marks::empty(), Marks::empty(), Marks::ESTIMATE]);
        let blast = Blast {
            source: None,
            weapon: weapon.map(|weapon| weapon.ours),
            damage: explosion.data.damage * dice.of(&[1.0, 2.0]),
            power: dice.of(&[1.0, 0.75, 0.26, 0.25, 0.1, 0.0]),
            stagger: explosion.data.stagger,
            is_nobodys: false,
        };
        let seed = dice.0.number();
        let ours = situation.ours(seed, |bout| bout.explosion(Hit::marked(marks), &blast));
        situation.begin(&game, marks, 1.0);
        let [aggressor, target] = there();
        let thing = weapon.map_or([0, 0], |weapon| [weapon.form, weapon.instance]);
        game.random(seed);
        call!(
            game,
            0x1_40fb_ef10,
            fn(Address, Address, Address, &[Address; 2], Address, f32, f32),
            situation.hit,
            aggressor,
            target,
            &thing,
            loaded.address(explosion.id),
            blast.damage,
            blast.power
        );
        situation.compare(&game, "explosion", &ours, round);
        situation.end(&game);
    }
}

/// Traps, damage from nowhere, and things that fall on somebody.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn traps_and_falling_things_hurt_the_same() {
    let mut game = game();
    let mut situation = Situation::new(&mut game);
    let mut dice = Dice(Random::new(4));
    let (trap_data, touch_data) = (zeros(0x60), zeros(0x40));
    for round in 0..rounds(30_000) {
        situation.change(&game, &mut dice);
        situation.weapon = None;
        let seed = dice.0.number();
        situation.begin(&game, Marks::empty(), 1.0);
        let damage = dice.number();
        let [aggressor, target] = there();
        let what = round % 3;
        let ours = match what {
            0 => {
                let trap = Trap {
                    source: Some(key(SOURCE)),
                    damage: damage + 2.0,
                    place: dice.place(),
                    direction: dice.place(),
                    push: dice.number(),
                    stagger: dice.0.integer_between(0, 6),
                    material: dice.0.below(100),
                };
                write(trap_data, 0, SOURCE);
                write(trap_data, 0x4, [damage, 2.0]);
                write(trap_data, 0x10, trap.push);
                write(trap_data, 0x18, trap.stagger as f32 + 0.5);
                write(trap_data, 0x20, trap.direction.extend(0.0).to_array());
                write(trap_data, 0x30, trap.place.extend(0.0).to_array());
                write(trap_data, 0x40, trap.material);
                SCENE.with_borrow_mut(|scene| scene.is_nobodys = true);
                situation.ours(seed, |bout| bout.trap(&trap))
            }
            1 => situation.ours(seed, |bout| bout.harm(damage)),
            _ => {
                let bone =
                    (!dice.is(3)).then(|| (dice.place(), dice.0.below(27).checked_sub(1).map(|limb| limb as u8)));
                // Only the player throws with their mind.
                let is_player = SCENE.with_borrow(|scene| scene.aggressor.as_ref().is_some_and(|who| who.is_player));
                let collision = Collision {
                    damage,
                    touch: Touch { place: dice.place(), normal: dice.place(), velocity: dice.place(), body: None },
                    thrown_by_mind: (is_player && dice.is(2)).then(|| dice.0.between(0.0, 3.0)),
                    is_own: dice.is(5),
                    bone,
                };
                for (place, vector) in
                    [(0, collision.touch.place), (0x10, collision.touch.normal), (0x20, collision.touch.velocity)]
                {
                    write(touch_data, place, vector.extend(0.0).to_array());
                }
                SCENE.with_borrow_mut(|scene| {
                    scene.is_nobodys = collision.thrown_by_mind.is_none();
                    (scene.thrown_by_mind, scene.is_own, scene.bone) =
                        (collision.thrown_by_mind, collision.is_own, bone);
                });
                situation.ours(seed, |bout| bout.collision(&collision))
            }
        };
        game.random(seed);
        match what {
            0 => call!(game, 0x1_40fb_e1d0, fn(Address, Address, Address), situation.hit, trap_data, target),
            1 => {
                call!(
                    game,
                    0x1_40fb_ed90,
                    fn(Address, Address, Address, f32),
                    situation.hit,
                    aggressor,
                    target,
                    damage
                );
            }
            _ => call!(
                game,
                0x1_40fb_f0e0,
                fn(Address, Address, Address, f32, Address),
                situation.hit,
                0,
                target,
                damage,
                touch_data
            ),
        }
        situation.compare(&game, one_of(what, &["trap", "harm", "collision"]), &ours, round);
        situation.end(&game);
    }
}

/// Commands of V.A.T.S. that hit or miss, and what it says before how much they will do.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn commands_do_the_same() {
    /// Something that is thrown, which can become critical also in a prediction.
    const THROW: u32 = 4;

    let mut game = game();
    let mut situation = Situation::new(&mut game);
    let mut dice = Dice(Random::new(5));
    for round in 0..rounds(20_000) {
        situation.change(&game, &mut dice);
        // It is always the player who aims, and somebody has to be there.
        if SCENE.with_borrow(|scene| {
            !scene.aggressor.as_ref().is_some_and(|aggressor| aggressor.is_player) || scene.target.is_none()
        }) {
            continue;
        }
        let (command, action) = some_command(&mut dice);
        situation.write_command(&command, action);
        SCENE.with_borrow_mut(|scene| scene.has_no_way = !command.is_melee);
        let ours_weapon = situation.weapon.map(|weapon| weapon.ours);
        let seed = dice.0.number();
        if dice.is(2) {
            let ours = situation.ours(seed, |bout| bout.command(Hit::default(), ours_weapon, command));
            situation.begin(&game, Marks::empty(), 1.0);
            game.random(seed);
            call!(game, 0x1_40fb_e050, fn(Address, &Address), situation.hit, &situation.command);
            situation.compare(&game, "command", &ours, round);
            situation.end(&game);
        } else {
            let marks = if action == THROW { Marks::empty() } else { Marks::NO_CHANCE };
            let (ours, seen, _) = situation.ours(seed, |bout| bout.predict_command(ours_weapon, command, marks));
            game.random(seed);
            let theirs = call!(game, 0x1_40fb_f390, fn(&Address) -> f32, &situation.command);
            assert_eq!(seen, take_seen(), "{round}");
            assert!(same(ours, theirs), "{round}: {ours} here, {theirs} in the game");
        }
    }
}

/// How strong each weapon of the owner is, as others judge it.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn weapons_are_as_strong() {
    let mut game = game();
    let mut situation = Situation::new(&mut game);
    let mut dice = Dice(Random::new(6));
    let (mut with_explosion, mut with_magic) = (0, 0);
    for round in 0..rounds(20_000) {
        situation.change(&game, &mut dice);
        let weapon = situation.weapon;
        let ours_weapon = weapon.map(|weapon| weapon.ours);
        let (ammo, ammo_address) = (situation.ammo, SCENE.with_borrow(|scene| scene.ammo));
        let seed = dice.0.number();
        let (ours, seen, _) = situation.ours(seed, |bout| bout.predict(ours_weapon, ammo));
        let [aggressor, target] = there();
        let thing = weapon.map_or([0, 0], |weapon| [weapon.form, weapon.instance]);
        game.random(seed);
        let theirs = call!(
            game,
            0x1_40fb_f4e0,
            fn(Address, Address, &[Address; 2], Address) -> f32,
            aggressor,
            target,
            &thing,
            ammo_address
        );
        let asked = take_seen();
        with_explosion += u32::from(asked.iter().any(|seen| matches!(seen, Seen::Perks { place: 99 | 124, .. })));
        with_magic += u32::from(ours_weapon.is_some_and(|weapon| !weapon.additions.enchantments.is_empty()));
        assert_eq!(seen, asked, "{round}");
        // The sign of a 0 does not count.
        assert!(
            ours == theirs || same(ours, theirs),
            "{round}: {ours} here, {theirs} in the game, {:?}",
            ours_weapon.map(|w| w.form.id)
        );
    }
    assert!(with_explosion > 20 && with_magic > 20, "{with_explosion} {with_magic}");
}

/// How much of each kind of damage the weapons of the owner do to things that can break.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn weapons_damage_things_the_same() {
    thread_local!(static QUEUED: std::cell::RefCell<Vec<(f32, u32)>> = const { std::cell::RefCell::new(Vec::new()) });

    extern "win64" fn can_break(_: Address) -> bool {
        true
    }
    extern "win64" fn damage(_: Address, _: Address, amount: f32, resistance: Address) {
        let resistance = people::id(resistance).map_or(0, |id| id.0);
        QUEUED.with_borrow_mut(|queued| queued.push((amount, resistance)));
    }

    let mut game = game();
    let situation = Situation::new(&mut game);
    let mut changes = Changes::default();
    // SAFETY: each has as many arguments as it looks at, in the places of the original's.
    unsafe {
        changes.replace(
            &mut game,
            &[(0x1_4013_a360, can_break as *const c_void), (0x1_40d5_92a0, damage as *const c_void)],
        );
    }
    let forms = &situation.arsenal.loaded.forms;
    let (mut dice, mut count) = (Dice(Random::new(9)), 0);
    for weapon in &situation.arsenal.weapons {
        let factor = dice.number();
        write(situation.hit, at::WEAPON, [weapon.form, weapon.instance]);
        call!(game, 0x1_40fb_fc00, fn(Address, Address, f32), situation.hit, zeros(0x100), factor);
        let hit = Hit { weapon: Some(weapon.ours), ..Hit::default() };
        let ours = hit.damage_to_thing(factor, forms);
        let ours: Vec<_> = ours.iter().map(|(amount, value)| (*amount, value.map_or(0, |value| value.id.0))).collect();
        assert_eq!(ours, QUEUED.take(), "{:?}", weapon.ours.form.id);
        count += ours.len();
    }
    write(situation.hit, at::WEAPON, [0_usize; 2]);
    assert!(count > 100, "{count}");
}
