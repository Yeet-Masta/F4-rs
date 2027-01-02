//! What is true in the made-up world, for both sides.

use f4_ai::{
    detection::{Awareness, Levels},
    life::{KnockedDown, LifeState, Movement},
    packages::{
        places::Kind,
        tree::{
            guard::suspicion::Bearing,
            live::Posture,
            walk::{follow::LeadingPerson, patrol::Post},
            whole::Errand,
        },
    },
};
use f4_navigation::walk::{Body, Motion};
use f4_world::time::TimeStamp;
use glam::Vec3;

use crate::scene::{COUNT, ME, PLAYER, Scene};

/// To where a thing is linked.
pub fn linked(scene: &Scene, number: usize) -> Option<usize> {
    let next = (number * 5 + scene.seed as usize % 7 + 3) % (COUNT + 2);
    scene.things.get(next).filter(|thing| !thing.is_gone).map(|_| next)
}

/// Whether somebody sits on a mount.
pub fn is_mounted(scene: &Scene, number: usize) -> bool {
    match number {
        ME => scene.facts.is_mounted,
        _ => scene.ask_slowly("mounted", &[number as u32]).below(8) == 0,
    }
}

/// How far somebody is in sitting or lying down.
pub fn posture(scene: &Scene, number: usize) -> Posture {
    if number == ME { scene.facts.posture } else { scene.things[number].posture }
}

pub fn room_around(scene: &Scene, number: usize) -> f32 {
    scene.ask_slowly("room around", &[number as u32]).between(10.0, 60.0)
}

pub fn body(scene: &Scene, number: usize) -> Body {
    let thing = &scene.things[number];
    Body {
        position: thing.position,
        angles: thing.angles,
        motion: Motion { direction: thing.angles, speed: thing.speed },
        ..Body::default()
    }
}

pub fn leading(scene: &Scene, number: usize) -> Option<LeadingPerson> {
    let thing = scene.things.get(number).filter(|thing| thing.kind == Kind::Actor && !thing.is_gone)?;
    Some(LeadingPerson {
        mover: crate::scene::key(number),
        body: body(scene, number),
        is_moving: thing.speed > 0.0,
        movement: thing.movement,
        sneaks: false,
        scale: 1.0,
        rides: is_mounted(scene, number),
        height: 120.0,
        is_player: number == PLAYER,
        is_sprinting: false,
        is_swimming: false,
        is_under_water: false,
        water: None,
        leads_follower: false,
        way_end: None,
    })
}

pub fn follows_escort(scene: &Scene, number: usize) -> bool {
    scene.ask_slowly("follows escort", &[number as u32]).below(2) == 0
}

pub fn is_cell_private(scene: &Scene) -> bool {
    scene.ask_slowly("private", &[]).below(4) == 0
}

pub fn is_sky_marker(scene: &Scene, number: usize) -> bool {
    scene.things[number].kind == Kind::Marker && scene.seed.is_multiple_of(3)
}

pub fn post(scene: &Scene, number: usize) -> Option<Post> {
    let thing = scene.things.get(number).filter(|thing| !thing.is_gone)?;
    Some(Post {
        place: scene.place_of(number),
        heading: thing.angles.z,
        kind: thing.kind,
        is_marker: matches!(thing.kind, Kind::Marker | Kind::HeadingMarker),
        is_in_sky: is_sky_marker(scene, number),
        floats: thing.floats,
        is_special: false,
        seconds: (number % 2 == 0).then_some(1.5),
    })
}

pub fn water_height(scene: &Scene, position: Vec3) -> f32 {
    scene.ask("water", &position.to_array().map(|number| (number * 0.25).round() as i32 as u32)).between(-300.0, 300.0)
}

/// Whether somebody is in a fight. The player often is, so that others protect them.
pub fn is_in_combat(scene: &Scene, number: usize) -> bool {
    match number {
        ME => scene.facts.is_in_combat,
        _ => scene.is("in combat", &[number as u32], 2),
    }
}

pub fn sees(scene: &Scene, number: usize) -> bool {
    scene.is("sees", &[number as u32], 3)
}

pub fn may_warn(scene: &Scene) -> bool {
    scene.is("may warn", &[], 2)
}

pub fn is_way_valid(scene: &Scene) -> bool {
    !scene.is("way is not valid", &[], 5)
}

pub fn has_time_to_search(scene: &Scene) -> bool {
    !scene.is("has no time", &[], 4)
}

pub fn is_late_way_found(scene: &Scene) -> bool {
    scene.is("late way", &[], 2)
}

pub fn found_place(scene: &Scene, way: u32) -> Option<Vec3> {
    let mut random = scene.ask_slowly("found", &[way]);
    (random.below(4) != 0).then(|| Vec3::new(random.between(-300.0, 300.0), random.between(-300.0, 300.0), 0.0))
}

pub fn had_time(scene: &Scene) -> bool {
    scene.is("had time", &[], 2)
}

pub fn rough_distance(from: Vec3, goal: Vec3) -> f32 {
    from.distance(goal) * 1.25
}

pub fn behind_others(_: &Scene, _: usize) -> f32 {
    0.0
}

/// How fast somebody is for something. What they want depends on the limits, so it shows if these differ.
pub fn movement_for(scene: &Scene, errand: Errand) -> Movement {
    match errand {
        Errand::Travel => Movement::WALKS,
        Errand::Approach { distance, limits: [short, long] } => {
            if distance > long {
                Movement::RUNS
            } else if distance < short {
                Movement::WALKS
            } else {
                scene.facts.movement
            }
        }
    }
}

/// The things that are doors to other places.
pub fn doors(scene: &Scene) -> Vec<usize> {
    [COUNT - 2, COUNT - 1].into_iter().filter(|&number| !scene.things[number].is_gone).collect()
}

pub fn is_locked(scene: &Scene, number: usize) -> bool {
    scene.ask_slowly("locked", &[number as u32]).below(2) == 0
}

pub fn has_key(scene: &Scene, number: usize) -> bool {
    scene.ask_slowly("key", &[number as u32]).below(3) == 0
}

pub fn can_get_behind(scene: &Scene, number: usize) -> bool {
    scene.ask_slowly("behind", &[number as u32]).below(4) != 0
}

/// Whether somebody may use a thing. What nobody owns is for everybody.
pub fn may_use(scene: &Scene, thing: usize, who: usize, needs_owner: bool) -> bool {
    scene.ask_slowly("may use", &[thing as u32, who as u32, needs_owner.into()]).below(2) == 0
}

pub fn is_owned(scene: &Scene, number: usize) -> bool {
    scene.ask_slowly("owned", &[number as u32]).below(2) == 0
}

/// Whether nothing keeps somebody from moving.
pub fn can_move(scene: &Scene, number: usize) -> bool {
    match number {
        ME => scene.facts.can_move,
        _ => scene.ask_slowly("can move", &[number as u32]).below(4) != 0,
    }
}

pub fn can_go_straight_to(scene: &Scene, _: Vec3) -> bool {
    scene.is("straight", &[], 2)
}

pub fn is_player_talking(scene: &Scene) -> bool {
    scene.is("player talks", &[], 4)
}

pub fn is_busy(scene: &Scene) -> bool {
    scene.is("busy", &[], 15)
}

pub fn holder(scene: &Scene, number: usize) -> Option<usize> {
    let mut random = scene.ask_slowly("holder", &[number as u32]);
    (random.below(3) == 0).then(|| 2 + random.below(2) as usize).filter(|&who| !scene.things[who].is_gone)
}

pub fn bearing(scene: &Scene, number: usize) -> Bearing {
    let mut random = scene.ask_slowly("bearing", &[number as u32]);
    Bearing {
        life: if scene.things[number].is_dead { LifeState::Dead } else { LifeState::Alive },
        knocked_down: if random.below(6) == 0 { KnockedDown::Down } else { KnockedDown::No },
        is_paralyzed: number != ME && random.below(8) == 0,
    }
}

pub fn has_keyword(scene: &Scene, number: usize) -> bool {
    scene.ask_slowly("keyword", &[number as u32]).below(2) == 0
}

/// Without a rank, somebody is no member.
pub fn faction_rank(scene: &Scene, number: usize) -> Option<i32> {
    let rank = scene.ask_slowly("rank", &[number as u32]).below(4) as i32 - 1;
    (rank >= 0).then_some(rank)
}

pub fn known(scene: &Scene) -> Vec<usize> {
    (PLAYER..COUNT)
        .filter(|&number| scene.things[number].kind == Kind::Actor && !scene.things[number].is_gone)
        .filter(|&number| scene.ask_slowly("known", &[number as u32]).below(3) != 0)
        .collect()
}

pub fn awareness(scene: &Scene, number: usize) -> Option<Awareness> {
    let mut random = scene.ask("awareness", &[number as u32]);
    let clock = scene.facts.clock;
    (random.below(5) != 0).then(|| Awareness {
        levels: Levels { sight: random.integer_between(-30, 30) as i16, sound: random.integer_between(-30, 30) as i16 },
        in_sight: random.below(2) == 0,
        unobstructed: random.below(2) == 0,
        noticed_at: TimeStamp::from_now(-random.between(0.0, 20.0), clock),
        ..Awareness::default()
    })
}

pub fn would_attack(scene: &Scene, number: usize) -> bool {
    scene.ask_slowly("would attack", &[number as u32]).below(3) == 0
}

pub fn would_fight_back(scene: &Scene, number: usize) -> bool {
    scene.ask_slowly("would fight back", &[number as u32]).below(3) == 0
}

pub fn way_left(scene: &Scene, way: u32) -> Option<f32> {
    let mut random = scene.ask("way left", &[way]);
    (way != 0).then(|| if random.below(3) == 0 { 0.0 } else { random.between(0.0, 800.0) })
}
