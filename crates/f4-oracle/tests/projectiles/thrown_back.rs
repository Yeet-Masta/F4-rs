//! Shots that somebody with a perk for it throws back, against the game's `Projectile::ProcessImpacts`.

use std::{cell::Cell, ffi::c_void};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::projectile::Projectile as Record;
use f4_gameplay::projectile::{Event, Projectile, Rules, Shot, SpellCarried, State, contact::Ricochet};
use f4_oracle::game::{Game, game};

use crate::{
    FRAME_TIME, Precision, construct, forward, hits, launch_data, let_fly,
    ours::Around,
    pair, place,
    stage::{self, Owner, Seen, Wall, at, get, put},
    update,
};

/// What perks are asked for: `ENTRY_POINT_RICOCHET_CHANCE`.
const CHANCE: u32 = 0x2c;
/// Where a projectile of the game has the weapon that it comes from.
const WEAPON: usize = 0x238;

thread_local! {
    /// Whether somebody has such a perk, the health that they have, and the most that they can have.
    static PERSON: Cell<(bool, [f32; 2])> = const { Cell::new((false, [0.0; 2])) };
}

extern "win64" fn has_perk(_person: usize, entry: u8) -> bool {
    u32::from(entry) == CHANCE && PERSON.get().0
}

extern "win64" fn health(_values: usize, value: usize) -> f32 {
    if value == HEALTH { PERSON.get().1[0] } else { 0.0 }
}

extern "win64" fn full_health(_values: usize, value: usize) -> f32 {
    if value == HEALTH { PERSON.get().1[1] } else { 0.0 }
}

/// Stands for the actor value, at which nobody looks.
const HEALTH: usize = 0x1234;

extern "win64" fn actor_values() -> usize {
    thread_local!(static LIST: usize = {
        let list = stage::zeros(0x400);
        put(list, 0xd8, HEALTH);
        list
    });
    LIST.with(|&list| list)
}

extern "win64" fn middle(reference: usize, middle: usize) -> usize {
    put(middle, 0, get::<[f32; 3]>(reference, at::PLACE));
    middle
}

extern "win64" fn nothing() -> usize {
    0
}

fn prepare(game: &mut Game) {
    /// The place of `HasPerkEntries` among the functions of people, and where they have those for their actor values.
    const HAS_PERK: usize = 0x858;
    const VALUES: usize = 0x58;
    const ANSWERED: [(usize, *const c_void); 5] = [
        (0x14006b1f0, actor_values as *const c_void),
        (0x140408bd0, middle as *const c_void),  // TESObjectREFR::GetObjectCenter
        (0x140d6fdc0, nothing as *const c_void), // Actor::GetBodyPartData
        (0x14082f700, nothing as *const c_void), // BGSAudio::GetSoundDescriptor
        (0x140ae2b70, nothing as *const c_void), // the picture of the perk
    ];

    stage::prepare(game);
    hits::prepare(game);
    let person = game.create_form(Tag(*b"ACHR")).unwrap().address;
    let (functions, of_values): (usize, usize) = (get(person, 0), get(person, VALUES));
    let of_people = [
        (get(functions, HAS_PERK), has_perk as *const c_void),
        (get(of_values, 0x8), health as *const c_void),
        (get(of_values, 0x10), full_health as *const c_void),
    ];
    for (address, function) in ANSWERED.into_iter().chain(of_people) {
        // SAFETY: each has as many arguments as it looks at, in the places of the original's.
        unsafe { game.replace(address, function) };
    }
}

/// What happened to shots at somebody.
#[derive(Debug, Default)]
struct Count {
    thrown_back: u32,
    /// Although they have the perk, and it came from a weapon.
    kept: u32,
    others: u32,
}

/// A shot of the original and of ours at somebody.
struct Throwing {
    around: Around,
    rules: Rules,
    theirs: usize,
    ours: Projectile,
    random: Random,
    /// Only what comes from a weapon can be thrown back.
    is_spell: bool,
    has_perk: bool,
}

/// The health that somebody has, and the most that they can have: some have none at all, and some more than that.
fn healths(random: &mut Random) -> [f32; 2] {
    let most = [0.0, 100.0, random.between(1.0, 500.0)][random.below(3) as usize];
    [most * [0.0, 1.0, random.unit(), 1.2][random.below(4) as usize], most]
}

impl Throwing {
    /// Begins a shot of `shooter`, an object or somebody, at `target`, as if from `weapon`.
    fn begin(game: &Game, number: u32, [shooter, target, weapon]: [usize; 3], random: &mut Random) -> Self {
        const CLASSES: [(u32, usize, usize); 2] =
            [(Record::MISSILE, 0x140fc3220, 0x140fc46c0), (Record::ARROW, 0x140fa20c0, 0x140fa25c0)];
        const FULL_HEALTH_PART: usize = 0x1437276b0;
        const FORM_TYPE: usize = 0x1a;
        const PERSON_TYPE: u8 = 0x41;

        let (motion, constructor, prepare) = CLASSES[random.below(2) as usize];
        let mut pair = pair(game, random, &[motion]);
        pair.set_flags(pair.record.flags & !(Record::EXPLODES | Record::HAS_OTHER_TRIGGER));
        for (offset, field) in [(0xc8, &mut pair.record.speed), (0xcc, &mut pair.record.range)] {
            *field = field.clamp(1_000.0, 20_000.0);
            put(pair.form.address, offset, *field);
        }
        let origin = place(random, 5_000.0);
        let angles = [random.angle(), random.between(-1.2, 1.2)];
        let is_person = get::<u8>(shooter, FORM_TYPE) == PERSON_TYPE;
        put(shooter, at::PLACE, (origin + place(random, 100.0)).to_array());
        let references = vec![shooter, target];
        let theirs = construct(game, constructor, launch_data(&pair, origin, angles, shooter, 0));
        // The original's spell is only a shot without a weapon, so the rest of what it does is not compared.
        let is_spell = random.below(8) == 0;
        put(theirs, WEAPON, if is_spell { 0 } else { weapon });

        let [health, most_health] = healths(random);
        let has_perk = random.below(4) != 0;
        let most = [0.0, 0.5, 1.0, random.unit()][random.below(4) as usize];
        PERSON.set((has_perk, [health, most_health]));
        let health = if most_health > 0.0 { health / most_health } else { 0.0 };
        let mut rules = Rules::default();
        rules.ricochets.full_health = [0.25, random.unit()][random.below(2) as usize];
        // SAFETY: a number of the game.
        unsafe { *game.global(FULL_HEALTH_PART) = rules.ricochets.full_health };

        let way = forward(angles);
        let wall = Wall {
            point: origin + way * random.between(50.0, 900.0),
            normal: (place(random, 0.7) - way).normalize(),
            layer: 1,
            owner: Owner::Person(1),
            ..Wall::default()
        };
        let around = Around {
            walls: vec![wall],
            has_heights: true,
            has_person_as_shooter: is_person,
            ricochet: has_perk.then_some(Ricochet { most, health }),
            ..Around::new(game, &[is_person, true], references.clone())
        };
        let body = stage::set(game, around.walls.clone(), references, false);
        stage::STAGE.with_borrow_mut(|stage| {
            stage.flying = theirs;
            stage.with_model = theirs;
            stage.holds_on = true;
            stage.shooter = stage::handle(game, shooter);
            stage.perks = vec![(CHANCE, 2, most)];
        });
        stage::place_body(body, origin);
        let damage = [0.0, 10.0][random.below(2) as usize];
        put(theirs, at::DAMAGE, damage);
        hits::give_model(theirs, body, origin, angles);
        let_fly(game, theirs, prepare, 0);
        put(theirs, at::TIMER, pair.record.explosion_time);

        let shot = Shot {
            spell: is_spell.then(SpellCarried::default),
            ..around.shot(origin, angles, Some(0), None, damage, State::empty())
        };
        let design = around.design(&pair.record, false);
        let mut own_random = game.random(number);
        let mut events = Vec::new();
        let mut moment = around.moment(0.0, &rules, &mut own_random, &mut events);
        let ours = Projectile::launch(design, &shot, &mut moment).expect("a projectile");
        Self { around, rules, theirs, ours, random: own_random, is_spell, has_perk }
    }

    /// Lets a frame pass on both sides, and compares them. Once it hit, it says whether it was thrown back.
    fn advance(&mut self, game: &Game, seconds: f32, case: &str) -> Option<bool> {
        const SHOOTER: usize = 0x1a8;
        const WAS_THROWN_BACK: u64 = 1 << 36;

        let mut events = Vec::new();
        update(game, self.theirs);
        self.ours.update(&mut self.around.moment(seconds, &self.rules, &mut self.random, &mut events));
        let (mut seen, mut theirs_seen) = (hits::seen_after_hit(&self.around, &events), stage::seen());
        // To which side a shot turns over that falls off along its own way, as those do that are thrown back, hangs on
        // the last bits. `hits` compares it for all others.
        for seen in [&mut seen, &mut theirs_seen] {
            seen.retain(|seen| !matches!(seen, Seen::Spun { .. }));
        }
        // As in `hits`, what falls off flies a little differently.
        let precision = Precision::Near(if hits::is_thrown(&seen) { 0.02 } else { 1e-5 });
        if !self.is_spell {
            precision.assert_same_events(&seen, &theirs_seen, case);
        }
        let was_thrown_back = get::<u64>(self.theirs, at::FLAGS) & WAS_THROWN_BACK != 0;
        assert_eq!(self.ours.state.contains(State::RICOCHETED), was_thrown_back, "{case}");
        let index = self.ours.shooter.map(|key| self.around.index(key));
        let shooter = index.map_or(0, |index| stage::handle(game, self.around.references[index]));
        assert_eq!(shooter, get::<u32>(self.theirs, SHOOTER), "the shooter, {case}");
        events.iter().any(|event| matches!(event, Event::Hit(_))).then_some(was_thrown_back)
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn they_throw_back_the_same() {
    const SHOTS: u32 = if cfg!(debug_assertions) { 4_000 } else { 40_000 };
    const FRAMES: usize = 120;
    const SECONDS: f32 = 1.0 / 60.0;

    let mut game = game();
    prepare(&mut game);
    // SAFETY: a number of the game.
    unsafe { *game.global(FRAME_TIME) = SECONDS };
    let weapon = game.create_form(Tag(*b"WEAP")).unwrap().address;
    let shooters = [false, true].map(|is_person| stage::reference(&game, is_person));
    let target = stage::reference(&game, true);
    let mut random = Random::new(9);
    let mut count = Count::default();
    for number in 0..SHOTS {
        let shooter = shooters[random.below(2) as usize];
        let mut throwing = Throwing::begin(&game, number, [shooter, target, weapon], &mut random);
        for frame in 0..FRAMES {
            let around = &throwing.around;
            let case = format!("shot {number}, frame {frame}, {:?}, {:?}", around.ricochet, around.walls);
            if let Some(was_thrown_back) = throwing.advance(&game, SECONDS, &case) {
                *match (was_thrown_back, throwing.has_perk && !throwing.is_spell) {
                    (true, _) => &mut count.thrown_back,
                    (false, true) => &mut count.kept,
                    (false, false) => &mut count.others,
                } += 1;
                break;
            }
        }
    }
    println!("{count:?}");
    let Count { thrown_back, kept, others } = count;
    assert!([thrown_back, kept, others].into_iter().min() > Some(SHOTS / 20), "{count:?}");
}
