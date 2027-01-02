//! Cover that somebody has: whether it still protects them, on which side they fight, where they aim, and how high it is.

use std::sync::Arc;

use f4_ai::combat::{
    cover::{CoverPlace, CoverSettings, Edge, Enemy, Hidden, Leaner, PlaceFlags, Side, Stance, heights_on_way},
    formulas::Range,
};
use f4_core::random::Random;
use f4_forms::navmesh::NavMesh;
use f4_navigation::Meshes;
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use glam::Vec3;

use crate::{
    actor::{self, Answers, answers, set_answers, set_stance},
    case::on_meshes,
    ground::Ground,
    hiding::{Counts, look_around},
    seekers::{GameEdge, game_edge, is_same_but_for_triangle},
    taken::{Found, GamePlace, MAP, is_same_place, new_map},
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
        ..answers()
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
    again: [usize; 2],
    gone: usize,
    renumbered: usize,
    /// Meshes that were left out of this, as several triangles have the same piece of cover.
    shared: usize,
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

/// Lets everybody give up their places and take them again, as far as there is still room.
fn take_again(ground: &Ground, found: &mut Found, checks: &mut Checks, random: &mut Random) {
    const TAKE: usize = 0x1_4100_bdf0;
    let settings: CoverSettings = ground.game.settings(0);
    for _ in 0..found.places.len() * 2 {
        let number = random.below(found.places.len() as u32) as usize;
        if random.below(2) == 0 {
            found.release(&ground.game, number);
        }
        let (key, theirs) = found.places[number];
        let now = any_enemy(found.ours.place(key).unwrap(), random);
        set_answers(now);
        let is_ours = found.ours.claim_again(key, now.half_width.max(now.length) * 2.0, &settings);
        // SAFETY: the signature is that of the original.
        let is_theirs = unsafe { ground.game.function::<unsafe extern "win64" fn(usize) -> bool>(TAKE)(theirs) };
        assert_eq!(is_ours, is_theirs);
        checks.again[usize::from(is_ours)] += 1;
        found.check(&ground.game);
    }
}

/// Whether several triangles have the same piece of cover. Which of them stands for it depends on a hash table in the game.
fn is_shared(mesh: &NavMesh, piece: u16) -> bool {
    mesh.cover_places.values().filter(|&&other| other == piece).count() > 1
}

/// Changes the mesh of a place in both programs, and lets them look which edges are still there.
fn change_mesh(ground: &Ground, meshes: &mut Meshes, found: &mut Found, checks: &mut Checks, random: &mut Random) {
    const CHECK: usize = 0x1_4100_5690;
    /// Where a mesh has the addresses of its corners and of its pieces of cover.
    const CORNERS: usize = 0x10;
    const PIECES: usize = 0x88;
    let settings: CoverSettings = ground.game.settings(0);
    let (key, _) = found.places[random.below(found.places.len() as u32) as usize];
    let edge = found.ours.place(key).unwrap().edge;
    let mut mesh = meshes.get(meshes.key(edge.mesh).unwrap()).unwrap().clone();
    let first = usize::from(edge.pieces[0]);
    let corner = usize::from(mesh.covers[first].vertices[0]);
    let single: Vec<_> = (0..mesh.covers.len())
        .filter(|&piece| mesh.covers[piece].data & 3 == 0 && !is_shared(&mesh, piece as u16))
        .collect();
    if random.below(3) == 0 && corner < mesh.vertices.len() {
        mesh.vertices[corner][0] += [1.0, 3.9, 4.1, 50.0][random.below(4) as usize];
    } else if edge.pieces[0] == edge.pieces[1] {
        mesh.covers.swap(first, single[random.below(single.len() as u32) as usize]);
    }
    // SAFETY: the mesh has as many corners and pieces in the game, and keeps them there.
    unsafe {
        let game_mesh = GameForm { address: ground.address(ground.meshes.key(edge.mesh).unwrap()) };
        let corners = std::ptr::with_exposed_provenance_mut::<[f32; 3]>(game_mesh.get(CORNERS));
        corners.copy_from(mesh.vertices.as_ptr(), mesh.vertices.len());
        let pieces = std::ptr::with_exposed_provenance_mut::<([u16; 2], u32)>(game_mesh.get(PIECES));
        for (number, piece) in mesh.covers.iter().enumerate() {
            pieces.add(number).write((piece.vertices, piece.data));
        }
    }
    meshes.insert(edge.mesh, Arc::new(mesh)).unwrap();
    let before: Vec<_> = found.places.iter().map(|&(key, _)| *found.ours.place(key).unwrap()).collect();
    found.ours.check_edges(meshes, &settings);
    // SAFETY: the signature is that of the original, and the map is the one of the game.
    unsafe {
        let map = *ground.game.global::<usize>(MAP);
        ground.game.function::<unsafe extern "win64" fn(usize)>(CHECK)(map);
    }
    found.check(&ground.game);
    for (&(key, theirs), before) in found.places.iter().zip(before) {
        let (ours, theirs) = (found.ours.place(key).unwrap(), crate::taken::place_at(theirs));
        assert_eq!(ours.flags.bits(), theirs.flags);
        assert!(is_same_but_for_triangle(&ours.edge, &theirs.edge), "{ours:#?} and not {theirs:#?}");
        checks.gone += usize::from(ours.flags != before.flags);
        checks.renumbered += usize::from(ours.edge.pieces != before.edge.pieces);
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
        take_again(ground, &mut found, &mut checks, random);
        let mut meshes = Meshes::default();
        for (key, form) in ground.meshes.all() {
            meshes.insert(form, Arc::new(ground.meshes.get(key).unwrap().clone())).unwrap();
        }
        let has_shared_piece = |&(key, _): &(_, _)| {
            let Edge { mesh, pieces, .. } = found.ours.place(key).unwrap().edge;
            is_shared(meshes.get(meshes.key(mesh).unwrap()).unwrap(), pieces[0])
        };
        if found.places.iter().any(has_shared_piece) {
            checks.shared += 1;
            return;
        }
        for _ in 0..20 {
            change_mesh(ground, &mut meshes, &mut found, &mut checks, random);
        }
    });
    println!("{checks:?}");
    let all = [checks.good, checks.safe, checks.turned, checks.again].concat();
    assert!(
        all.iter().all(|&count| count > 50)
            && checks.aimed > 300
            && checks.joined > 30
            && checks.gone > 20
            && checks.renumbered > 20,
        "{checks:?}"
    );
}
