//! What is below and above a thing.

use f4_core::{
    maths::{AngleOrder, Transform, rotation::from_angles},
    random::Random,
};
use f4_gameplay::settlement::placing::{Footing, Item, Kind, Purpose, Rules, View};
use f4_oracle::game::Game;
use f4_physics::{Filter, Near, Physics, Pose, Sought};
use glam::{Quat, Vec3};

use crate::{
    havok::Number,
    items::{has_same_sides, take, vary},
    original::{Object, array, call, read, room},
    stage::{Area, Placed, Stage, prepare, write_transform},
    world::{Description, Ours, PARTS, load},
};

/// Where the game's `GroundInfo` has its parts.
mod at {
    pub const SUPPORTS: usize = 0x00;
    pub const THING: usize = 0x28;
    pub const CEILING_THING: usize = 0x30;
    pub const HEIGHT: usize = 0x38;
    pub const HEIGHT_IN_MIDDLE: usize = 0x3c;
    pub const CEILING: usize = 0x40;
    pub const SUNK: usize = 0x44;
    pub const PART: usize = 0x50;
    pub const CEILING_PART: usize = 0x54;
    pub const FITS_DEPTH: usize = 0x58;
    pub const IS_GROUND: usize = 0x59;
    pub const IS_UNSUPPORTED: usize = 0x5a;
    pub const IS_BLOCKED: usize = 0x5b;
}

/// A place with the same things in both worlds.
pub struct Both<'a> {
    pub stage: Stage<'a>,
    pub ours: Ours,
    /// The things of the game, by our numbers.
    pub placed: Vec<Placed<'a>>,
}

impl<'a> Both<'a> {
    pub fn new(game: &'a Game) -> Self {
        Self { stage: Stage::new(game), ours: Ours::new(), placed: Vec::new() }
    }

    pub fn add(&mut self, what: &Description, place: Vec3, heading: f32, is_joined: bool) {
        let id = 0x200 + self.placed.len() as u32;
        let angles = Vec3::Z * heading;
        let placed = self.stage.add(id, what, place, angles, false);
        let group = self.stage.bodies(&placed).first().map_or(0, |(_, state)| (state.filter >> 16) as u16);
        if is_joined {
            self.stage.join(&placed);
        }
        let ours = self.ours.add(what, place, angles, group, is_joined);
        for (ours, (_, theirs)) in ours.iter().zip(self.stage.bodies(&placed)) {
            let is_same = ours.translation.abs_diff_eq(theirs.place.translation, 0.1)
                && ours.rotation.abs_diff_eq(theirs.place.rotation, 1e-3);
            assert!(is_same, "{}: ours {ours:?}, theirs {:?}", what.name, theirs.place);
        }
        self.placed.push(placed);
    }

    pub fn set_area(&mut self, area: Area) {
        self.stage.set_area(area);
        self.ours.area = area;
    }

    pub fn look(&mut self, view: View) {
        self.stage.look(&view);
        self.ours.view = view;
    }

    /// Our number of a reference.
    pub fn number(&self, reference: Object) -> Option<usize> {
        self.placed.iter().position(|placed| placed.reference == reference)
    }

    /// Our number of what a body of the game belongs to.
    pub fn owner(&mut self, body: Number) -> Option<usize> {
        let bodies: Vec<_> = self.placed.iter().map(|placed| self.stage.bodies(placed)).collect();
        bodies.iter().position(|bodies| bodies.iter().any(|(number, _)| *number == body))
    }
}

/// Some things around the middle, on a floor.
pub fn surround(both: &mut Both, parts: &[Description], random: &mut Random) {
    let any = |random: &mut Random| parts[random.below(parts.len() as u32) as usize].clone();
    for place in 0..7 {
        let mut what = if place < 2 { parts[random.below(4) as usize].clone() } else { any(random) };
        what.kind = match random.below(12) {
            0 => Kind::Land,
            1 => Kind::Tree,
            2 => Kind::Plant,
            3 => Kind::Other,
            4 => Kind::Solid { is_stackable: false },
            _ => Kind::Solid { is_stackable: true },
        };
        what.set_clear(random.below(2) == 0);
        let spread = if place < 2 { 60.0 } else { 250.0 };
        let at = Vec3::new(random.signed_unit() * spread, random.signed_unit() * spread, random.between(-60.0, 30.0));
        let at = if place == 6 { at.with_z(random.between(100.0, 400.0)) } else { at };
        both.add(&what, at, random.between(0.0, 6.0), random.below(6) == 0);
    }
}

/// Whether the search for the ground begins inside of something. The game then takes any of the things there, by where
/// they are in its tree of boxes.
pub fn begins_inside(
    both: &Both,
    item: &Item<'_>,
    at: &Transform,
    footing: &Footing<usize>,
    falls: bool,
    eyes: f32,
) -> bool {
    let Some(shape) = item.sides().get(item.flattest()).and_then(Option::as_ref) else { return false };
    let foot = if item.can_sink() { item.foot } else { 0.0 };
    let bottom = at.translation.z - foot;
    let top = if falls { bottom } else { (bottom + item.height().min(128.0)).max(eyes) };
    let top = footing.ceiling.as_ref().map_or(top, |ceiling| top.min(ceiling.height));
    let pose = Pose { position: at.translation.with_z(top), rotation: Quat::from_mat3(&at.rotation) };
    let sought = Sought { filter: Filter { group: 6, ..Filter::default() }, layers: Some(0x2002_201e) };
    let mut hits = Vec::new();
    both.ours.engine.closest(&Near { shape, pose, distance: 0.1, sought }, &mut hits);
    !hits.is_empty()
}

fn height(number: f32) -> Option<f32> {
    (number != f32::MIN).then_some(number)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_ground_is_found() {
    let mut random = Random::new(3);
    let parts = load(&PARTS);
    let game = prepare();
    let rules: Rules = game.settings(0);
    let (mut found, mut inside, mut total, mut kept, mut others) = (0, 0, 0, 0, Vec::new());
    for scene in 0..100 {
        let mut both = Both::new(&game);
        surround(&mut both, &parts, &mut random);
        for thing in 0..4 {
            let mut what = parts[random.below(parts.len() as u32) as usize].clone();
            vary(&mut what, &mut random);
            let held = both.stage.add(0x100 + thing, &what, Vec3::Z * 2000.0, Vec3::ZERO, true);
            let data = take(&both.stage, &held);
            let points = what.points();
            let item = Item::new(&what.when_taken(&points, held.transform()), &rules);
            if !has_same_sides(&item, data) {
                continue;
            }
            for question in 0..8 {
                let place = Vec3::new(
                    random.signed_unit() * 250.0,
                    random.signed_unit() * 250.0,
                    random.between(-100.0, 300.0),
                );
                let at = Transform {
                    rotation: from_angles(AngleOrder::Zxy, Vec3::Z * random.between(0.0, 6.0)),
                    translation: place,
                    scale: 1.0,
                };
                let eyes = random.between(0.0, 250.0);
                let eye = Vec3::new(0.0, -500.0, eyes);
                let direction = (place - eye).normalize();
                both.look(View { place: eye, direction, heading: 0.0, player: eye.with_z(eyes - 120.0), eyes });
                let other = random.below(both.placed.len() as u32) as usize;
                let (purpose, ignored, falls) = match random.below(4) {
                    0 => (Purpose::Fall(other), both.placed[other].reference, true),
                    1 => (Purpose::Snap(other), both.placed[other].reference, false),
                    _ => (Purpose::Hold, 0, false),
                };
                let (info, there) = (room(0x80), room(0x50));
                write_transform(there, &at);
                call!(
                    &game,
                    0x1_4020_58d0,
                    fn(Object, Object, Object, Object, Object, bool),
                    info,
                    data,
                    held.reference,
                    there,
                    ignored,
                    falls,
                );
                let ours = Footing::find(&both.ours, &item, &at, purpose, eyes, &rules);
                if begins_inside(&both, &item, &at, &ours, falls, eyes) {
                    inside += 1;
                    continue;
                }
                total += 1;
                let mut wrong = Vec::new();
                let mut same = |what: &str, ours: Option<f32>, theirs: f32| {
                    let theirs = height(theirs);
                    let is_same = match (ours, theirs) {
                        (Some(ours), Some(theirs)) => (ours - theirs).abs() < 0.3,
                        (ours, theirs) => ours == theirs,
                    };
                    if !is_same {
                        wrong.push(format!("{what}: ours {ours:?}, theirs {theirs:?}"));
                    }
                };
                same("height", ours.height, read(info, at::HEIGHT));
                same("height in the middle", ours.height_in_middle, read(info, at::HEIGHT_IN_MIDDLE));
                same("ceiling", ours.ceiling.map(|ceiling| ceiling.height), read(info, at::CEILING));
                same("sunk", ours.sunk, read(info, at::SUNK));
                let mut equal = |what: &str, ours: String, theirs: String| {
                    if ours != theirs {
                        wrong.push(format!("{what}: ours {ours}, theirs {theirs}"));
                    }
                };
                let flags = [at::FITS_DEPTH, at::IS_GROUND, at::IS_UNSUPPORTED, at::IS_BLOCKED];
                let flags = flags.map(|flag| read::<bool>(info, flag));
                let own = [ours.fits_depth, ours.is_ground, ours.is_unsupported, ours.is_blocked];
                equal("flags", format!("{own:?}"), format!("{flags:?}"));
                let theirs: Vec<Object> = array(info, at::SUPPORTS);
                let theirs: Vec<_> = theirs.into_iter().filter_map(|thing| both.number(thing)).collect();
                equal("supports", format!("{:?}", ours.supports), format!("{theirs:?}"));
                // The game keeps what it met before, and adds what it meets then. Ours has only what is nearest.
                let things = [
                    (ours.rests_on, ours.rests_on_part, at::THING, at::PART),
                    (
                        ours.ceiling.and_then(|ceiling| ceiling.thing),
                        ours.ceiling.and_then(|ceiling| ceiling.part),
                        at::CEILING_THING,
                        at::CEILING_PART,
                    ),
                ];
                for (own, part, thing_at, part_at) in things {
                    let theirs = both.number(read(info, thing_at));
                    let their_part = both.owner(read(info, part_at));
                    let is_same = match (own, part) {
                        (Some(own), _) => theirs == Some(own),
                        (None, Some(_)) => their_part.is_some(),
                        (None, None) => theirs.is_none() && their_part.is_none(),
                    };
                    if is_same {
                        kept +=
                            usize::from(own.is_some() == theirs.is_some() && part.is_some() == their_part.is_some());
                    } else {
                        equal("thing", format!("{own:?} {part:?}"), format!("{theirs:?} {their_part:?}"));
                    }
                }
                found += usize::from(ours.height.is_some());
                if !wrong.is_empty() {
                    others.push(format!(
                        "{scene} {thing} {question} {} {purpose:?} {:?} at {place}: {wrong:#?}",
                        what.name, what.traits
                    ));
                }
            }
        }
    }
    println!("{inside} inside, {total} places, {found} with ground, {} others, {kept} with one thing", others.len());
    others.iter().take(5).for_each(|other| println!("{other}"));
    // Where a ball meets an edge, it can be a little too steep to stand on in one of both worlds.
    assert!(found > 300 && others.len() * 40 <= total, "{} of {total}", others.len());
}
