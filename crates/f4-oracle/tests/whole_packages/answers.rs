//! What is true in the made-up world, for both sides.

use std::sync::OnceLock;

use f4_ai::{
    life::Movement,
    packages::{
        places::Kind,
        tree::{
            walk::{follow::LeadingPerson, patrol::Post},
            whole::Errand,
        },
    },
};
use f4_forms::Forms;
use f4_navigation::walk::{Body, Motion};
use glam::Vec3;

use crate::scene::{COUNT, ME, PLAYER, Scene};

/// No forms are there: both sides only see numbers of them.
pub fn forms() -> &'static Forms {
    static FORMS: OnceLock<Forms> = OnceLock::new();
    FORMS.get_or_init(Forms::default)
}

/// To where a thing is linked.
pub fn linked(scene: &Scene, number: usize) -> Option<usize> {
    let next = (number * 5 + scene.seed as usize % 7 + 3) % (COUNT + 2);
    scene.things.get(next).filter(|thing| !thing.is_gone).map(|_| next)
}

pub fn is_resting(scene: &Scene, number: usize) -> bool {
    scene.ask_slowly("rests", &[number as u32]).below(8) == 0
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
        rides: false,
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

pub fn detects(scene: &Scene, number: usize) -> Option<bool> {
    [None, Some(true), Some(false)][scene.ask("detects", &[number as u32]).below(3) as usize]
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
