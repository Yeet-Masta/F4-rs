//! Hits that land on people of all kinds.

use f4_ai::life::Protection;
use f4_core::{formulas::difficulty::Difficulty, random::Random};
use f4_formats::plugin::Tag;
use f4_forms::{Any, Link, instance::MadeWeapon, person::Attack};
use f4_gameplay::hit::{
    Hit, Marks, Touch,
    taken::{Circumstances, Encounter, Opponent, Rules, SlowFrame, Source, SourceKind, Struck},
};
use f4_oracle::game::{Game, game};

use super::{
    Address, Changes, Dice, call,
    people::{AGGRESSOR, SOURCE, TARGET, counted, key, somebody_else},
    read, rounds,
    stage::{BLAMED, Note, Ours, Stage, stage},
    struck::{self, Cast, FACTS, Facts, at, cast, set_cast, variable},
    weapons::{Arsenal, Body, Weapon},
    write, zeros,
};

const DIFFICULTIES: [Difficulty; 7] = [
    Difficulty::VeryEasy,
    Difficulty::Easy,
    Difficulty::Normal,
    Difficulty::Hard,
    Difficulty::VeryHard,
    Difficulty::Survival,
    Difficulty::TrueSurvival,
];

/// Where `HitData` has its fields, and `BGSAttackData` the force that throws people over.
mod of_hit {
    pub const NORMAL: usize = 0x10;
    pub const AGGRESSOR: usize = 0x40;
    pub const TARGET: usize = 0x44;
    pub const SOURCE: usize = 0x48;
    pub const ATTACK: usize = 0x50;
    pub const WEAPON: usize = 0x58;
    pub const CRITICAL_EFFECT: usize = 0x68;
    pub const EFFECT: usize = 0x70;
    pub const AMMO: usize = 0x80;
    pub const HEALTH: usize = 0x90;
    pub const STAGGER: usize = 0xac;
    pub const PUSH: usize = 0xb8;
    pub const MARKS: usize = 0xc4;
    pub const PLACE_OF_WEAPON: usize = 0xc8;
    pub const LIMB: usize = 0xd0;
    pub const KNOCKDOWN: usize = 0x40;
}

/// What came from the aggressor.
#[derive(Clone, Debug)]
struct Thing {
    form: Option<Tag>,
    /// Nothing if it is no explosion.
    limbs: Option<Vec<Option<u8>>>,
    is_nuke: bool,
    vibrates: bool,
    is_projectile: bool,
    blamed: Option<Opponent>,
}

/// One case, as ours has it.
struct Case {
    hit: Hit<'static>,
    target: Struck<'static>,
    aggressor: Option<Opponent>,
    thing: Option<Thing>,
    fists: Option<Weapon>,
    weapon: Option<Weapon>,
    body: Option<Body>,
    circumstances: Circumstances,
    vats: u32,
    rules: Rules,
}

fn limb(dice: &mut Dice) -> Option<u8> {
    dice.0.below(28).checked_sub(2).map(|limb| limb as u8)
}

fn some_hit(arsenal: &Arsenal, weapon: Option<Weapon>, dice: &mut Dice) -> Hit<'static> {
    let forms = &arsenal.loaded.forms;
    let spells: Vec<_> = forms.spells.iter().map(|form| form.id).collect();
    let ammo: Vec<_> = forms.ammo.iter().collect();
    let attack = (!dice.is(3)).then(|| Attack { knockdown: dice.of(&[0.0, 0.0, 5.0, 12.5]), ..Attack::default() });
    Hit {
        aggressor: None,
        target: Some(key(TARGET)),
        source: None,
        touch: Touch { place: dice.place(), normal: dice.vector(1.0), ..Touch::default() },
        attack,
        weapon: weapon.map(|weapon| weapon.ours),
        ammo: dice.is(2).then(|| &dice.of(&ammo).data),
        critical_effect: dice.is(2).then(|| Link::new(dice.of(&spells))),
        effect: dice.is(3).then(|| Link::<Any>::new(dice.of(&spells))),
        health: dice.of(&[0.0, 5.0, 12.5, 80.0, 400.0]),
        total: dice.of(&[0.0, 10.0, 99.5, 500.0]),
        limb_damage: dice.of(&[0.0, 5.0, 30.0, 200.0]),
        part_blocked: dice.of(&[0.0, 0.0, 0.3, 1.0]),
        stagger: dice.0.below(5),
        push: dice.of(&[0.0, 0.0, 100.0, 900.0]),
        marks: Marks::from_bits_retain(dice.0.number() & dice.0.number() & 0x1f_ffff),
        equip_index: Some(dice.0.below(3)),
        limb: if dice.is(4) { Some(1) } else { limb(dice) },
        ..Hit::default()
    }
}

impl Case {
    fn new(game: &Game, arsenal: &'static Arsenal, dice: &mut Dice) -> Self {
        let is_player = dice.0.below(3);
        let opponent = |number: u32, is_player: bool, dice: &mut Dice| Opponent {
            key: key(number),
            is_player,
            place: dice.place(),
            is_in_kill_move: dice.is(8),
            starts_no_fights: dice.is(8),
        };
        let aggressor = (!dice.is(5)).then(|| opponent(AGGRESSOR, is_player == 1, dice));
        let thing = dice.is(2).then(|| {
            const FORMS: [&[u8; 4]; 8] = [b"WEAP", b"ALCH", b"EXPL", b"DEBR", b"PROJ", b"PROJ", b"ACTI", b"NPC_"];
            let is_explosion = dice.is(2);
            Thing {
                form: (is_explosion || !dice.is(8)).then(|| Tag(*dice.of(&FORMS))),
                limbs: is_explosion.then(|| (0..dice.0.below(5)).map(|_| limb(dice)).collect()),
                is_nuke: dice.is(3),
                vibrates: dice.is(2),
                is_projectile: !is_explosion && dice.is(2),
                blamed: dice.is(2).then(|| opponent(BLAMED, false, dice)),
            }
        });
        let weapon = (!dice.is(5)).then(|| dice.of(&arsenal.weapons));
        let body = (!dice.is(12)).then(|| dice.of(&arsenal.bodies));
        let mut hit = some_hit(arsenal, weapon, dice);
        hit.aggressor = aggressor.map(|aggressor| aggressor.key);
        hit.source = thing.as_ref().map(|_| key(SOURCE));
        let vats = dice.of(&[0, 0, 1, 2]);
        let target = Struck {
            key: key(TARGET),
            is_player: is_player == 2,
            is_processed: !dice.is(30),
            place: dice.place(),
            heading: dice.0.between(-7.0, 7.0),
            body: body.map(|body| body.ours),
            protection: Protection { is_essential: dice.is(6), is_protected: dice.is(6) },
            is_in_kill_move: dice.is(6),
            is_in_shared_animation: dice.is(6),
            is_in_power_armor: dice.is(6),
            stays_seated: dice.is(4),
            has_model: !dice.is(8),
            can_lose_limbs_alive: dice.is(2),
            is_silent: dice.is(6),
            is_greeting: dice.is(6),
            speed_factor: dice.of(&[0.0, 1.0, 1.0, 1.0]),
            is_never_pushed: dice.is(6),
            rides_flying: dice.is(6),
            can_flinch: is_player != 2 && !dice.is(3),
            slow_frame: SlowFrame {
                seconds: dice.of(&[0.016, 0.0399, 0.04, 0.042, 0.043, 0.1]),
                is_close: !dice.is(4),
                distance: (!dice.is(4)).then(|| dice.of(&[0.0, 1351.0, 1352.0, 5000.0])),
            },
        };
        Self {
            hit,
            target,
            aggressor,
            thing,
            fists: (!dice.is(6)).then(|| dice.of(&arsenal.weapons)),
            weapon,
            body,
            circumstances: Circumstances {
                difficulty: dice.of(&DIFFICULTIES),
                is_in_vats: vats != 0,
                is_paused: dice.is(5),
                time_factor: dice.of(&[1.0, 0.25]),
            },
            vats,
            rules: game.settings(if dice.is(4) { 0 } else { dice.0.number() }),
        }
    }

    /// Lets ours land, with the random numbers that the game gets too. Returns the next of them.
    fn land(&self, arsenal: &Arsenal, seed: u32) -> u32 {
        let source = self.thing.as_ref().map(|thing| Source {
            kind: match &thing.limbs {
                Some(limbs) => SourceKind::Explosion { limbs, is_nuke: thing.is_nuke, vibrates: thing.vibrates },
                None if thing.is_projectile => SourceKind::Projectile,
                None => SourceKind::Other,
            },
            form: thing.form,
            blamed: thing.blamed,
        });
        let mut random = Random::new(seed);
        // Parts do not change what perks see of fists.
        let fists =
            self.fists.map(|fists| MadeWeapon::new(fists.ours.form, &Default::default(), &arsenal.loaded.forms));
        Encounter {
            forms: &arsenal.loaded.forms,
            rules: &self.rules,
            hit: &self.hit,
            target: &self.target,
            aggressor: self.aggressor.as_ref(),
            source: source.as_ref(),
            fists: fists.as_ref(),
            circumstances: self.circumstances,
            world: &mut Ours { has_skeleton: self.target.can_flinch },
            random: &mut random,
        }
        .take();
        random.number()
    }

    /// Writes all of it into the objects of the game.
    fn write(&self, game: &Game, arsenal: &Arsenal, dice: &mut Dice) {
        let Self { hit, target, aggressor, thing, .. } = self;
        let mut cast = cast();
        let there = |number: u32, is_there: bool| if is_there { cast.actors[number as usize] } else { 0 };
        let blamed = thing.as_ref().and_then(|thing| thing.blamed);
        cast.objects = [
            0,
            there(AGGRESSOR, aggressor.is_some()),
            there(TARGET, true),
            there(SOURCE, thing.is_some()),
            there(BLAMED, blamed.is_some()),
        ];
        cast.body = self.body.map_or(0, |body| body.theirs);
        write(cast.race, 0x5f8, self.fists.map_or(0, |fists| fists.form));
        write(variable::USUAL_FISTS, 0, self.fists.map_or(0, |fists| fists.form));
        cast.original = 0;
        if let Some(thing) = thing {
            self.write_thing(thing, &mut cast, dice);
        }
        self.write_people(&cast, blamed.as_ref(), dice);
        self.write_hit(game, arsenal, &cast, hit);
        set_cast(cast);
        let vats: Address = read(variable::VATS, 0);
        write(vats, 0x40, self.vats);
        let menus: Address = read(variable::MENUS, 0);
        write(menus, 0x1e0, u32::from(self.circumstances.is_paused));
        write(variable::TIME_FACTOR, 0, self.circumstances.time_factor);
        write(variable::FRAME, 0, target.slow_frame.seconds);
        struck::place_bones();
    }

    fn write_thing(&self, thing: &Thing, cast: &mut Cast, dice: &mut Dice) {
        const PERSON: u8 = 0x41;
        const TRAP: u8 = 0x40;
        const EXPLOSION_FLAGS: usize = 0x134;
        const NO_VIBRATION: u32 = 1 << 8;
        let source = cast.actors[SOURCE as usize];
        let number = thing.form.map_or(0, |form| f4_forms::form::number::number(form).unwrap());
        // A person from a leveled list has two forms, of which the first one counts.
        let from_list = thing.limbs.is_none() && !thing.is_projectile && dice.is(4);
        write(source, at::TYPE, if from_list { PERSON } else { TRAP });
        write(cast.base, at::TYPE, number as u8);
        write(cast.base, at::ID, 77_u32);
        write(cast.base, EXPLOSION_FLAGS, if thing.vibrates { 0 } else { NO_VIBRATION });
        let base = if thing.form.is_some() { cast.base } else { 0 };
        write(source, at::BASE, base);
        cast.original = if from_list && dice.is(2) { base } else { 0 };
        let limbs: Vec<[i32; 6]> =
            thing.limbs.iter().flatten().map(|limb| [limb.map_or(-1, i32::from), 0, 0, 0, 0, 0]).collect();
        write(cast.limbs, 0x10, limbs.len() as u32);
        write(cast.limbs, 0, limbs.leak().as_ptr());

        // The list of mini nukes: two others, and this one or a form of another type with its number.
        const EXPLOSION: u8 = 0x5a;
        let others = [(3_u32, EXPLOSION), (77, if thing.is_nuke { EXPLOSION } else { 0x33 }), (4, EXPLOSION)];
        let forms: Vec<Address> = others
            .iter()
            .map(|&(id, kind)| {
                let form = zeros(0x40);
                write(form, at::ID, id);
                write(form, at::TYPE, kind);
                form
            })
            .collect();
        let nukes: Address = read(variable::NUKES, 0);
        write(nukes, 0x20, forms.leak().as_ptr());
        write(nukes, 0x30, 3_u32);
    }

    fn write_people(&self, cast: &Cast, blamed: Option<&Opponent>, dice: &mut Dice) {
        const IN_KILL_MOVE: u32 = 1 << 14;
        const NEVER_PUSHED: u32 = 1 << 10;
        const DISTANCE: usize = 0x37c;
        const LOADED_FLAGS: usize = 0x20;
        const SITS: u32 = 0x8_0000;
        const SITS_MASK: u32 = 0xc_0000;
        let target = &self.target;
        let [_, aggressor, struck, _, other] = cast.actors;
        let mut starts_no_fights = [false; 5];
        for (actor, who) in [(aggressor, self.aggressor.as_ref()), (other, blamed)] {
            let Some(who) = who else { continue };
            write(actor, at::PLACE, who.place.extend(0.0).to_array());
            write(actor, at::FLAGS, if who.is_in_kill_move { IN_KILL_MOVE } else { 0 });
            starts_no_fights[if actor == aggressor { AGGRESSOR } else { BLAMED } as usize] = who.starts_no_fights;
        }
        write(struck, at::PLACE, target.place.extend(0.0).to_array());
        write(struck, at::FLAGS, if target.is_in_kill_move { IN_KILL_MOVE } else { 0 });
        write(struck, at::PROCESS, if target.is_processed { cast.process } else { 0 });
        write(cast.process, at::LEVEL, if target.slow_frame.is_close { 0_u8 } else { 1 });
        write(read(struck, at::RACE), 0x1a0, if target.is_never_pushed { NEVER_PUSHED } else { 0 });
        // The capsule is also what gets pushed, and there is always one. Nobody is far away from the camera at first.
        write(cast.capsule, DISTANCE, target.slow_frame.distance.unwrap_or(-1.0));
        // The keyword of the seat only counts for who sits.
        let posture = if target.stays_seated { SITS } else { dice.0.number() & SITS_MASK };
        write(struck, at::POSTURE, posture);
        // Three things keep the body from twitching.
        let why = if target.can_flinch { 3 } else { dice.0.below(3) };
        write(struck, at::SEEN, if why == 0 { 5_u32 } else { 7 });
        write(read(struck, at::LOADED), LOADED_FLAGS, u8::from(why != 1));
        write(struck, at::CONTROLLER, if stage(|stage| stage.fights) { cast.controller } else { 0 });
        let is_player = |who: Option<&Opponent>| who.is_some_and(|who| who.is_player);
        let (player, handle) = if target.is_player {
            (struck, TARGET)
        } else if is_player(self.aggressor.as_ref()) {
            (aggressor, AGGRESSOR)
        } else {
            (somebody_else(), 99)
        };
        variable::PLAYERS.iter().for_each(|&place| write(place, 0, player));
        write(variable::PLAYER_HANDLE, 0, handle);
        let thing = self.thing.as_ref();
        FACTS.set(Facts {
            is_explosion: thing.is_some_and(|thing| thing.limbs.is_some()),
            is_projectile: thing.is_some_and(|thing| thing.is_projectile),
            is_in_shared_animation: target.is_in_shared_animation,
            is_essential: target.protection.is_essential,
            is_protected: target.protection.is_protected,
            stays_seated: target.stays_seated,
            is_in_power_armor: target.is_in_power_armor,
            can_lose_limbs_alive: target.can_lose_limbs_alive,
            has_model: target.has_model,
            has_skeleton: target.can_flinch,
            is_silent: target.is_silent,
            is_greeting: target.is_greeting,
            speed_factor: target.speed_factor,
            rides_flying: target.rides_flying,
            since_flinch: if why == 2 { 0.0 } else { -0.01 },
            heading: target.heading,
            starts_no_fights,
            difficulty: DIFFICULTIES.iter().position(|one| *one == self.circumstances.difficulty).unwrap() as i32,
        });
    }

    fn write_hit(&self, game: &Game, arsenal: &Arsenal, cast: &Cast, hit: &Hit<'_>) {
        thread_local!(static ATTACK: Address = counted());
        let place = cast.hit;
        call!(game, 0x1_40fb_de20, fn(Address) -> Address, place);
        let loaded = arsenal.loaded;
        let ammo =
            hit.ammo.map(|ammo| loaded.forms.ammo.iter().find(|form| std::ptr::eq(&form.data, ammo)).unwrap().id);
        write(place, 0, hit.touch.place.extend(0.0).to_array());
        write(place, of_hit::NORMAL, hit.touch.normal.extend(0.0).to_array());
        write(place, of_hit::AGGRESSOR, self.aggressor.map_or(0, |_| AGGRESSOR));
        write(place, of_hit::TARGET, TARGET);
        write(place, of_hit::SOURCE, self.thing.as_ref().map_or(0, |_| SOURCE));
        let attack = ATTACK.with(|&attack| attack);
        if let Some(Attack { knockdown, .. }) = hit.attack {
            write(attack, of_hit::KNOCKDOWN, knockdown);
        }
        write(place, of_hit::ATTACK, hit.attack.map_or(0, |_| attack));
        write(place, of_hit::WEAPON, self.weapon.map_or([0, 0], |weapon| [weapon.form, weapon.instance]));
        write(place, of_hit::CRITICAL_EFFECT, hit.critical_effect.map_or(0, |spell| loaded.address(spell.id)));
        write(place, of_hit::EFFECT, hit.effect.map_or(0, |spell| loaded.address(spell.id)));
        write(place, of_hit::AMMO, ammo.map_or(0, |ammo| loaded.address(ammo)));
        write(place, of_hit::HEALTH, [hit.health, hit.total, hit.physical, hit.limb_damage, hit.part_blocked]);
        write(place, of_hit::STAGGER, hit.stagger);
        write(place, of_hit::PUSH, hit.push);
        write(place, of_hit::MARKS, hit.marks.bits());
        write(place, of_hit::PLACE_OF_WEAPON, hit.equip_index.unwrap());
        write(place, of_hit::LIMB, hit.limb.map_or(-1, i32::from));
    }
}

fn take_notes() -> Vec<Note> {
    stage(|stage| std::mem::take(&mut stage.notes))
}

fn compare(round: u32, ours: &[Note], theirs: &[Note], case: &Case) {
    let differs = (0..ours.len().max(theirs.len()))
        .find(|&index| !ours.get(index).zip(theirs.get(index)).is_some_and(|(a, b)| a.same(b)));
    if let Some(index) = differs {
        let Case { hit, aggressor, thing, circumstances, .. } = case;
        let target = Struck { body: None, ..case.target };
        let hit = Hit { weapon: None, ammo: None, ..hit.clone() };
        panic!(
            "case {round}, note {index}: {:?} here, {:?} in the game\n{:?}\n{hit:?}\n{target:?}\n{aggressor:?}\n{thing:?}\n{circumstances:?}",
            ours.get(index),
            theirs.get(index),
            ours.iter().map(|note| &note.what).collect::<Vec<_>>()
        );
    }
}

/// People of all bodies who are hit by all weapons: what they lose, how they react, and who hears of it, in the same order.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn hits_land_the_same() {
    /// Where the game has its random numbers.
    const GENERATOR: Address = 0x1_4384_4430;

    let mut game = game();
    let arsenal = Arsenal::of(&mut game);
    let _changes: Changes = struck::prepare(&mut game);
    set_cast(struck::make_cast(&game));
    let enchantments: Vec<_> = arsenal.loaded.forms.enchantments.iter().map(|form| Link::new(form.id)).collect();
    let mut dice = Dice(Random::new(11));
    let mut kinds = std::collections::BTreeMap::<String, u32>::new();
    for round in 0..rounds(60_000) {
        let case = Case::new(&game, arsenal, &mut dice);
        let start = Stage::new(dice.0.number(), dice.is(6), dice.is(3), &enchantments);
        let seed = dice.0.number();
        stage(|stage| *stage = start.clone());
        let left = case.land(arsenal, seed);
        let ours = take_notes();
        stage(|stage| *stage = start);
        case.write(&game, arsenal, &mut dice);
        game.random(seed);
        struck::land(&game);
        let theirs = take_notes();
        compare(round, &ours, &theirs, &case);
        assert_eq!(left, call!(game, 0x1_41b1_3390, fn(Address) -> u32, GENERATOR), "random numbers in case {round}");
        for note in ours {
            let kind: String = note.what.split(' ').take(2).collect::<Vec<_>>().join(" ");
            *kinds.entry(kind.trim_end_matches(char::is_numeric).to_owned()).or_default() += 1;
        }
    }
    let wanted = [
        "count nuke",
        "say blocked",
        "say hit",
        "note damage",
        "restore",
        "recharge ",
        "critical ",
        "effect ",
        "legs",
        "stagger",
        "stumble",
        "stagger crippled",
        "recoil ",
        "block",
        "flinch",
        "hold",
        "cripple ",
        "break ",
        "push body",
        "push back",
        "throw",
        "bleed",
        "stain",
        "pain from",
        "shake ",
    ];
    for kind in wanted {
        let count = kinds.get(kind).copied().unwrap_or(0);
        assert!(count >= 20, "only {count} cases with {kind}: {kinds:?}");
    }
}
