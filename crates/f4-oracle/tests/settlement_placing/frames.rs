//! Pictures in which a thing is held, one after the other, as the game's own update of the workshop makes them.

use std::f32::consts::TAU;

use f4_core::{
    maths::{AngleOrder, Transform, rotation::to_angles},
    random::Random,
};
use f4_gameplay::settlement::{
    placement::Problem,
    placing::{Carried, Frame, Held, Hold, Item, Obstacle, Placing, Rules, View},
    snapping::{Steps, names_fit},
};
use glam::{Mat3, Vec3};

use crate::{
    grounds::{Both, begins_inside, surround},
    items::{has_same_sides, vary},
    original::{self, Object, call, read, write},
    stage::{Area, Placed, Stage, prepare},
    world::{Description, PARTS, load, set_dirt},
};

/// Where the game keeps what it knows about the thing that is held.
pub mod at {
    pub const ITEM: usize = 0x1_458d_fe60;
    pub const HELD: usize = 0x1_458d_f96c;
    pub const WORKBENCH: usize = 0x1_458d_fdbc;
    pub const OFFSET: usize = 0x1_458d_fe40;
    pub const MIDDLE: usize = 0x1_458d_fe50;
    pub const HEADING: usize = 0x1_458d_f604;
    pub const TURNED: usize = 0x1_458d_f608;
    pub const IS_LEVEL: usize = 0x1_458d_f5e6;
    pub const CANDIDATE: usize = 0x1_458d_f628;
    pub const CANDIDATES: usize = 0x1_458d_f62c;
    pub const SNAPPED_TO: usize = 0x1_458d_fe5c;
    pub const STATUS: usize = 0x1_458d_f5ee;
    pub const SHOWN_STATUS: usize = 0x1_458d_f5ef;
    pub const IS_MOVED: usize = 0x1_458d_f5f0;
    /// Whether things that stand already are moved, and no new one is built.
    pub const EDITS: usize = 0x1_436d_ba81;
    pub const IS_GROUP: usize = 0x1_458d_f5f1;
    pub const WAITING: usize = 0x1_458d_f60c;
    pub const RESTS_ON: usize = 0x1_458d_fda8;
    pub const IS_SNAPPED: usize = 0x1_458d_f616;
    /// A setting.
    pub const USES_GRID: usize = 0x1_436d_c320;
    pub const EXIT: usize = 0x1_458d_f5eb;
}

pub fn handle(stage: &Stage, reference: Object) -> u32 {
    let mut handle = 0_u32;
    call!(stage.game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, reference, &mut handle);
    handle
}

/// Lets the game begin to build something.
pub fn begin(stage: &Stage, held: &Placed, workbench: Object) {
    call!(stage.game, 0x1_4024_1160, fn(Object), at::ITEM);
    write(at::HELD, 0, handle(stage, held.reference));
    write(at::WORKBENCH, 0, handle(stage, workbench));
    write(at::OFFSET, 0, [0.0_f32, 300.0, 0.0]);
    write(at::MIDDLE, 0, [0.0_f32; 3]);
    for place in [at::HEADING, at::TURNED, at::WAITING] {
        write(place, 0, 0.0_f32);
    }
    for place in [at::CANDIDATE, at::CANDIDATES, at::SNAPPED_TO, at::RESTS_ON] {
        write(place, 0, 0_u32);
    }
    for place in
        [at::IS_LEVEL, at::STATUS, at::SHOWN_STATUS, at::IS_MOVED, at::EDITS, at::IS_GROUP, at::IS_SNAPPED, at::EXIT]
    {
        write(place, 0, 0_u8);
    }
}

/// The number that the game has for what is wrong.
pub fn status(obstacle: Option<Obstacle>) -> u8 {
    match obstacle {
        Some(Obstacle::Unknown) => 0,
        None => 1,
        Some(Obstacle::Floats) => 2,
        Some(Obstacle::Blocked) => 3,
        Some(Obstacle::Place(Problem::NeedsDirt)) => 4,
        Some(Obstacle::Place(Problem::Water)) => 5,
        Some(Obstacle::Place(_)) => 7,
        Some(Obstacle::Wires) => 9,
        Some(Obstacle::Unsupported) => 10,
        Some(Obstacle::Alone) => 11,
        Some(Obstacle::Crowded) => 12,
        Some(Obstacle::Waiting) => 13,
    }
}

/// Where a part of a building would have to be to fit to one that stands there, if both have points that do. `gone` is
/// what does not stand there any more.
pub fn fitting(random: &mut Random, both: &Both, item: &Item<'_>, heading: f32, gone: &[usize]) -> Option<Vec3> {
    let turn = |place: Vec3| f4_core::maths::rotation::from_angles(AngleOrder::Zxy, Vec3::Z * heading) * place;
    let mut places = Vec::new();
    for (number, thing) in both.ours.things.iter().enumerate() {
        if gone.contains(&number) {
            continue;
        }
        for point in thing.points().iter().filter(|point| point.is_for_parts()) {
            let own = item.points.iter().filter(|own| names_fit(own.name, point.name));
            places.extend(own.map(|own| thing.place.point(point.place) - turn(own.place)));
        }
    }
    (!places.is_empty()).then(|| places[random.below(places.len() as u32) as usize])
}

/// A view in which a held thing is beside something, and often about where it can snap to it.
fn first_view(random: &mut Random, both: &Both, item: &Item<'_>, hold: &Hold) -> View {
    let (heading, pitch) = (random.between(0.0, TAU), random.between(-0.6, 0.3));
    // A ceiling is only looked for above the eyes.
    let pitch = if item.traits.hangs { pitch.abs() + 0.2 } else { pitch };
    let noise = Vec3::from_array(std::array::from_fn(|_| random.signed_unit() * 40.0));
    let things = &both.ours.things;
    let fitting = fitting(random, both, item, heading, &[]).filter(|_| !item.traits.hangs);
    let goal = fitting.unwrap_or_else(|| {
        let thing = &things[random.below(things.len() as u32) as usize];
        if item.traits.hangs {
            // Right below it.
            let low = thing.place.point(thing.bounds.center().with_z(thing.bounds.min.z));
            return low - Vec3::Z * (item.height() - item.foot + random.between(-20.0, 60.0));
        }
        thing.place.point(thing.bounds.center().with_z(thing.bounds.max.z))
    });
    let turn = f4_core::maths::rotation::from_angles(AngleOrder::Zxy, Vec3::Z * heading);
    let place = goal + noise + turn * hold.middle - direction(heading, pitch) * hold.offset.y;
    look(place, heading, pitch)
}

/// The next view of somebody who walks and looks around.
pub fn next_view(random: &mut Random, before: &View) -> View {
    let step = Vec3::new(random.signed_unit(), random.signed_unit(), 0.0) * 12.0;
    let pitch = before.direction.z.asin() + random.signed_unit() * 0.05;
    look(before.place + step, before.heading + random.signed_unit() * 0.08, pitch.clamp(-1.2, 1.0))
}

pub fn look(place: Vec3, heading: f32, pitch: f32) -> View {
    View { place, direction: direction(heading, pitch), heading, player: place - Vec3::Z * 120.0, eyes: place.z }
}

fn direction(heading: f32, pitch: f32) -> Vec3 {
    let (sin, cos) = heading.sin_cos();
    Vec3::new(sin * pitch.cos(), cos * pitch.cos(), pitch.sin())
}

/// How a held thing is moved by hand.
fn handle_keys(
    random: &mut Random,
    both: &Both,
    placing: &mut Placing<usize>,
    item: &Item<'_>,
    held: &Placed,
    what: &Description,
    rules: &Rules,
) {
    let game = both.stage.game;
    let view = both.ours.view;
    let (is_left, amount) = (random.below(2) == 0, random.between(0.0, 3.0));
    let sign = if is_left { amount } else { -amount };
    let footing = placing.footing.clone();
    let hands = Held { around: &both.ours, item, place: held.place(), footing: &footing, view: &view, rules };
    match random.below(8) {
        0 => {
            call!(game, 0x1_4020_b310, fn(Object, bool, f32), both.stage.view, is_left, amount);
            placing.hold.pan(&hands, sign);
        }
        1 => {
            call!(game, 0x1_4020_b370, fn(Object, bool, f32), both.stage.view, is_left, amount);
            placing.hold.lift(&hands, sign);
        }
        2 => {
            // Where the game holds something, seen from the thing itself.
            let grip = held.transform().point(item.pivot.unwrap_or(what.ball.0));
            call!(game, 0x1_4020_b410, fn(Object, bool), both.stage.view, is_left);
            placing.hold.set_level(&view, is_left, Some(grip));
        }
        3 => {
            let is_press = random.below(2) == 0;
            call!(game, 0x1_4021_8210, fn(bool, f32, bool), is_left, amount, is_press);
            placing.hold.turn(is_left, amount, is_press, placing.snapped_to.is_some(), rules);
        }
        _ => {}
    }
}

/// What differs after a picture.
fn differences(both: &Both, placing: &Placing<usize>, ours: &Frame, held: &Placed) -> Vec<String> {
    let (place, heading) = held.pose();
    let turn = to_angles(AngleOrder::Zxy, &(Mat3::from_rotation_z(ours.heading - heading))).z;
    let mut wrong = Vec::new();
    if !ours.place.abs_diff_eq(place, 0.5) || turn.abs() > 0.01 {
        wrong.push(format!("place {} {}, theirs {place} {heading}", ours.place, ours.heading));
    }
    let theirs = read::<u8>(at::STATUS, 0);
    if status(placing.obstacle) != theirs {
        wrong.push(format!("status {:?}, theirs {theirs}", placing.obstacle));
    }
    let is_snapped = read::<bool>(at::IS_SNAPPED, 0);
    if placing.is_snapped != is_snapped {
        wrong.push(format!("snapped {}, theirs {is_snapped}", placing.is_snapped));
    }
    let candidates = [at::CANDIDATE, at::CANDIDATES].map(|place| read::<u32>(place, 0) as usize);
    if [placing.hold.candidate, placing.hold.candidates] != candidates {
        wrong.push(format!("candidates {:?}, theirs {candidates:?}", placing.hold));
    }
    if theirs == 1 && number_of(both, read(at::RESTS_ON, 0)) != placing.rests_on {
        wrong.push(format!("rests on {:?}", placing.rests_on));
    }
    wrong
}

#[test]
#[ignore = "needs the game's executable and files"]
fn held_things_go_to_the_same_places() {
    let parts = load(&PARTS);
    let game = prepare();
    let mut rules: Rules = game.settings(0);
    let steps: Steps = game.settings(0);
    let (mut total, mut snapped, mut fine, mut known, mut others) = (0, 0, 0, 0, Vec::new());
    // How often there is each reason.
    let mut seen = [0; 14];
    // In how many scenes each reason, and each way to stand, is the same and not.
    let mut ways = [(0, 0); 18];
    for scene in 0..300 {
        // Each scene has its own numbers, so that a difference in one changes no other.
        let mut random = Random::new(500 + scene);
        set_dirt(random.below(4) == 0);
        let mut both = Both::new(&game);
        surround(&mut both, &parts, &mut random);
        let workbench = both.stage.open_workshop();
        for placed in &both.placed {
            both.stage.link(placed.reference, workbench, original::known::ITEM);
        }
        let mut what: Description = parts[random.below(parts.len() as u32) as usize].clone();
        vary(&mut what, &mut random);
        if random.below(4) == 0 {
            what.remove_points();
        }
        what.traits.hangs |= random.below(6) == 0;
        let held = both.stage.add(0x100, &what, Vec3::Z * 1500.0, Vec3::ZERO, true);
        let points = what.points();
        let item = Item::new(&what.when_taken(&points, held.transform()), &rules);
        if !has_same_sides(&item, crate::items::take(&both.stage, &held)) {
            continue;
        }
        begin(&both.stage, &held, workbench);
        rules.uses_grid = random.below(2) == 0;
        write(at::USES_GRID, 0, rules.uses_grid);
        both.set_area(Area {
            water: (random.below(4) == 0).then(|| random.between(-60.0, 200.0)),
            border: (random.below(4) == 0).then(|| random.signed_unit() * 200.0),
        });
        let mut placing: Placing<usize> = Placing::default();
        let (middle, radius) = what.ball;
        placing.hold.push_away(radius, &rules);
        placing.hold.middle = item.pivot.unwrap_or(middle);
        let mut now = first_view(&mut random, &both, &item, &placing.hold);
        let mut same = [false; 18];
        for picture in 0..25 {
            if picture > 0 {
                now = next_view(&mut random, &now);
            }
            both.look(now);
            let shown = held.transform();
            if picture > 0 {
                handle_keys(&mut random, &both, &mut placing, &item, &held, &what, &rules);
            }
            let is_waiting = random.below(20) == 0;
            write(at::WAITING, 0, f32::from(u8::from(is_waiting)));
            call!(&game, 0x1_401e_f4e0, fn(Object), both.stage.view);
            let carried = Carried { wires_fit: true, is_inside: true };
            let ours = placing.frame(&both.ours, &item, &now, &shown, None, &rules, &steps, is_waiting, |_, _| carried);
            total += 1;
            let theirs = read::<u8>(at::STATUS, 0);
            seen[usize::from(theirs)] += 1;
            snapped += usize::from(read::<bool>(at::IS_SNAPPED, 0));
            fine += usize::from(theirs == 1);
            let wrong = differences(&both, &placing, &ours, &held);
            let way = match &item {
                item if item.facing.is_some() => 14,
                item if item.traits.hangs && placing.footing.ceiling.is_some() => 15,
                item if item.traits.hangs => 16,
                _ => 17,
            };
            if !wrong.is_empty() {
                let (at, _) = placing.hold.pose(&now);
                let at = Transform { translation: at, ..shown };
                let is_inside = begins_inside(&both, &item, &at, &placing.footing, false, now.eyes);
                let is_known = is_inside || has_no_ground(&placing, theirs) && wrong.len() == 1;
                known += usize::from(is_known);
                if !is_known {
                    [usize::from(theirs), way].into_iter().for_each(|way| ways[way].1 += 1);
                    others.push(format!("{scene} {picture} {} hangs {}: {wrong:#?}", what.name, item.traits.hangs));
                }
                // All that follows depends on this picture.
                break;
            }
            [usize::from(theirs), way].into_iter().for_each(|way| same[way] = true);
            held.follow();
            both.stage.sync(&held);
        }
        ways.iter_mut().zip(same).for_each(|(way, is_same)| way.0 += usize::from(is_same));
    }
    println!("{total} pictures, {snapped} snapped, {fine} fine, {known} known, {} others", others.len());
    println!("{seen:?} {ways:?}");
    others.iter().take(20).for_each(|other| println!("{other}"));
    assert!(snapped * 20 > total && fine * 20 > total, "the things have to snap and fit now and then");
    // Wires are not among these things, and no wire is laid.
    let is_seen = |status: usize| matches!(status, 0 | 6 | 8 | 9) || seen[status] > 0;
    assert!((0..seen.len()).all(is_seen), "each reason has to be there: {seen:?}");
    // Where a ball meets an edge, a tenth of a millimeter decides how high a thing stands, or whether it does.
    assert!(
        ways.iter().all(|(same, others)| others * 3 <= *same.max(&3)),
        "what is rare has to be the same too: {ways:?}"
    );
    // These are 7 and 42.
    assert!(others.len() <= 10 && known <= 45, "{} others, {known} known", others.len());
}

/// Our number of what a handle stands for.
fn number_of(both: &Both, number: u32) -> Option<usize> {
    both.placed.iter().position(|placed| handle(&both.stage, placed.reference) == number)
}

/// Whether the only difference is that we say that a plant needs dirt where there is no ground at all. The game leaves
/// the reason as it was in the picture before.
fn has_no_ground(placing: &Placing<usize>, theirs: u8) -> bool {
    const NEEDS_DIRT: u8 = 4;
    placing.obstacle == Some(Obstacle::Place(Problem::NeedsDirt)) && theirs != NEEDS_DIRT
}
