//! Cover that somebody has: whether it still protects them, on which side they fight, where they aim, and how high it is.

use f4_ai::combat::{
    cover::{CoverPlace, CoverSettings, Edge, Enemy, Hidden, Leaner, PlaceFlags, Side, Stance, heights_on_way},
    formulas::Range,
};
use f4_core::random::Random;
use f4_navigation::Meshes;
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::{
    actor::{self, Answers, answers, set_answers, set_stance},
    case::on_meshes,
    ground::Ground,
    hiding::{Counts, look_around},
    seekers::{GameEdge, GameStretch, game_edge, game_stretch},
    taken::{Found, GamePlace, is_same_place, new_map},
};

const SIDES: [Side; 2] = [Side::Left, Side::Right];
const STANCES: [Stance; 6] =
    [Stance::Standing, Stance::Crouched, Stance::VeryLow, Stance::Low, Stance::Mid, Stance::High];

fn write(place: usize, change: impl FnOnce(&mut GamePlace)) {
    // SAFETY: the game has made a place there that nobody else uses now.
    change(unsafe { &mut *std::ptr::with_exposed_provenance_mut::<GamePlace>(place) });
}

/// An enemy near the one from whom somebody hides, or elsewhere.
fn any_enemy(place: &CoverPlace, random: &mut Random) -> Answers {
    let far = [30.0, 300.0, 2000.0][random.below(3) as usize];
    let offset = Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit() * 0.3) * far;
    Answers {
        enemy: place.threat + offset,
        eye_height: random.between(0.0, 130.0),
        looks_here: random.below(2) == 0,
        stands: (STANCES[random.below(6) as usize], SIDES[random.below(2) as usize]),
        height: random.between(30.0, 130.0),
        half_width: random.between(5.0, 60.0),
        length: random.between(5.0, 60.0),
        reach: random.between(-40.0, 60.0),
        can_hit: random.below(4) != 0,
        angles: None,
    }
}

#[derive(Debug, Default)]
struct Checks {
    good: [usize; 2],
    safe: [usize; 2],
    turned: [usize; 2],
    aimed: usize,
    /// Ways along the cover to another edge.
    joined: usize,
}

/// Asks both programs about cover that somebody has found.
fn compare_use(ground: &Ground, found: &mut Found, actor: usize, checks: &mut Checks, random: &mut Random) {
    const IS_GOOD: usize = 0x1_4101_1200;
    const IS_SAFE: usize = 0x1_4101_14e0;
    const CHOOSE_SIDE: usize = 0x1_4100_ded0;
    const AIM: usize = 0x1_4101_1a90;
    let (game, settings): (&Game, CoverSettings) = (&ground.game, ground.game.settings(0));
    let (key, theirs) = found.places[random.below(found.places.len() as u32) as usize];
    let meshes = &ground.meshes;
    let ours = found.ours.place_mut(key).unwrap();
    let old = (*ours, crate::taken::place_at(theirs));
    // The fighter is there or not, and a place without cover says so.
    for flag in [PlaceFlags::IS_ENTERED, PlaceFlags::IS_GONE] {
        ours.flags.set(flag, random.below(if flag == PlaceFlags::IS_GONE { 12 } else { 2 }) == 0);
    }
    write(theirs, |place| place.flags = ours.flags.bits());
    let now = any_enemy(ours, random);
    set_answers(now);
    let radius = now.half_width.max(now.length);
    let hidden = Hidden { stands: now.stands, height: now.height };
    let away = now.enemy.distance(ours.hides_at);
    let range = Range { min: away * random.unit() * 1.1, max: away * (0.95 + random.unit()) };

    let enemy = Enemy { place: now.enemy, eye_height: now.eye_height, looks_here: now.looks_here };
    let eyes = now.enemy + Vec3::Z * now.eye_height;
    // SAFETY: the signatures are those of the original, and the actor has what these ask for.
    let (is_good, is_safe) = unsafe {
        type IsGood = unsafe extern "win64" fn(usize, usize, *const [f32; 2]) -> bool;
        type IsSafe = unsafe extern "win64" fn(usize, usize, *const [f32; 3]) -> bool;
        let is_good = game.function::<IsGood>(IS_GOOD)(actor, theirs, &[range.min, range.max]);
        (is_good, game.function::<IsSafe>(IS_SAFE)(actor, theirs, &eyes.to_array()))
    };
    assert_eq!(ours.is_good(&hidden, Some(&enemy), range, meshes, &settings), is_good, "{ours:#?} {now:?} {range:?}");
    assert_eq!(ours.is_safe(&hidden, eyes, &settings), is_safe, "{ours:#?} {now:?}");
    checks.good[usize::from(is_good)] += 1;
    checks.safe[usize::from(is_safe)] += 1;

    let stance = ours.stance;
    let (_, side) = now.stands;
    set_stance(actor, Some(stance));
    set_answers(Answers { stands: (stance, side), ..now });
    // The radius here is the one that the actor has for everything else.
    let angles = ours.aim_angles(stance, side, &Leaner { radius: now.length, reach: now.reach }, &settings);
    // SAFETY: as above.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(AIM)(actor, theirs) };
    assert_eq!(angles, answers().angles, "{ours:#?} {now:?}");
    checks.aimed += usize::from(angles.is_some());

    set_stance(actor, None);
    let leaner = |_| Leaner { radius, reach: now.reach.abs() };
    ours.choose_side(leaner, now.enemy, |_, _| now.can_hit, &settings);
    // SAFETY: as above.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(CHOOSE_SIDE)(actor, theirs) };
    assert!(
        is_same_place(ours, &crate::taken::place_at(theirs)),
        "{ours:#?} {:#?} {now:?}",
        crate::taken::place_at(theirs)
    );
    checks.turned[usize::from(ours.side() != old.0.side())] += 1;
    *ours = old.0;
    write(theirs, |place| *place = old.1);
}

/// Asks both programs how high an edge is.
fn compare_heights(ground: &Ground, edges: [&Edge; 2], checks: &mut Checks, random: &mut Random) {
    const AT: usize = 0x1_4100_8880;
    const BETWEEN: usize = 0x1_4100_89b0;
    const HIDES: usize = 0x1_4100_8bb0;
    const ON_WAY: usize = 0x1_4100_d960;
    let (game, meshes): (&Game, &Meshes) = (&ground.game, &ground.meshes);
    let in_game = edges.map(|edge| game_edge(ground, edge));
    let edge = edges[0];
    let mut any = |edge: &Edge| edge.length * (random.unit() * 1.2 - 0.1);
    let (at, to) = (any(edge), any(edge));
    let (from, to) = (at.min(to), at.max(to));
    let position = edge.at(at) + Vec3::Z * to.fract() * 200.0;
    let other = any(edges[1]);
    let (mut between, mut on_way) = ([0_u8; 2], [0_u8; 2]);
    let side = SIDES[random.below(2) as usize];
    // SAFETY: the signatures are those of the original.
    unsafe {
        let theirs = game.function::<unsafe extern "win64" fn(*const GameEdge, f32) -> u8>(AT)(&in_game[0], at);
        assert_eq!(edge.height_at(meshes, at), theirs, "{at} {edge:#?}");
        type Between = unsafe extern "win64" fn(*const GameEdge, f32, f32, *mut u8, *mut u8) -> bool;
        let [least, greatest] = &mut between;
        assert!(game.function::<Between>(BETWEEN)(&in_game[0], from, to, least, greatest));
        assert_eq!(edge.heights(meshes, [from, to]), Some(between), "{from} {to} {edge:#?}");
        type Hides = unsafe extern "win64" fn(*const GameEdge, *const [f32; 3]) -> bool;
        let theirs = game.function::<Hides>(HIDES)(&in_game[0], &position.to_array());
        assert_eq!(edge.hides(meshes, position), theirs, "{position} {edge:#?}");
        let (Some(ours), true) = (
            heights_on_way(meshes, (edge, from), (edges[1], other), side),
            is_on(edge, from) && is_on(edges[1], other),
        ) else {
            return;
        };
        type OnWay = unsafe extern "win64" fn(*const GameEdge, f32, *const GameEdge, f32, u32, *mut u8, *mut u8);
        let [least, greatest] = &mut on_way;
        let side = u32::from(side == Side::Right);
        game.function::<OnWay>(ON_WAY)(&in_game[0], from, &in_game[1], other, side, least, greatest);
        checks.joined += usize::from(edges[0].key() != edges[1].key());
        assert_eq!(ours, on_way, "{from} {other} {side} {edges:#?}");
    }
}

fn is_on(edge: &Edge, offset: f32) -> bool {
    (0.0..=edge.length).contains(&offset)
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn cover_is_used_the_same() {
    let mut checks = Checks::default();
    let actor = {
        let mut game = game();
        actor::prepare(&mut game);
        actor::actor()
    };
    on_meshes(150, |case, random| {
        let ground = case.ground;
        new_map(&ground.game);
        let mut found = Found::default();
        let mut counts = Counts::default();
        for _ in 0..30 {
            look_around(ground, &mut found, &mut counts, random);
        }
        if found.places.is_empty() {
            return;
        }
        for _ in 0..200 {
            compare_use(ground, &mut found, actor, &mut checks, random);
            let edges = [(); 2].map(|()| {
                let (key, _) = found.places[random.below(found.places.len() as u32) as usize];
                &found.ours.place(key).unwrap().edge
            });
            compare_heights(ground, edges, &mut checks, random);
        }
    });
    println!("{checks:?}");
    let all = [checks.good, checks.safe, checks.turned].concat();
    assert!(all.iter().all(|&count| count > 100) && checks.aimed > 300 && checks.joined > 30, "{checks:?}");
    let _ = (size_of::<GameStretch>(), game_stretch);
}
