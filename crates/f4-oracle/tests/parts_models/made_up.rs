//! Made-up meshes with places for parts, also such as no file of the owner has.

use std::ops::Range;

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::Nif;
use f4_forms::{
    Link,
    instance::{Assembly, Attached},
    part::Part,
};
use f4_oracle::scenes::SceneObject;
use f4_scene::{
    mesh::extra,
    parts::{Order, Paint, Piston, Thing, Viewer, Whole, put_together},
};

use super::{
    Address, call, original, read,
    things::{FORMS, Owned, forget_made_up, make_up},
    whole::{compare, is_same_place, place},
    zeros,
};

/// Names of nodes. Some are there twice in a mesh, and some have a number.
const NODES: [&str; 10] =
    ["Root", "Arm", "Arm|0", "Arm|1", "Hand", "hand", "Hand|01", "P-Barrel", "ProjectileNode", "Pole|x|0"];
/// Kinds of places. None is there in capitals and in small letters: which of both the game has then depends on what was
/// loaded before.
const KINDS: [&str; 12] =
    ["Barrel", "Mag", "Grip", "Arm|0", "Arm|1", "Arm|2", "Arm,2", "Arm", "PistonA", "PistonATarget", "Arm|1|0", ""];

/// Kinds of places without numbers and pistons.
pub const PLAIN: [&str; 4] = ["Barrel", "Mag", "Grip", "Arm"];

/// Writes a mesh.
#[derive(Default)]
struct Writer {
    names: Vec<String>,
    blocks: Vec<(&'static str, Vec<u8>)>,
}

impl Writer {
    fn name(&mut self, name: &str) -> i32 {
        let place = self.names.iter().position(|other| other == name).unwrap_or_else(|| {
            self.names.push(name.to_owned());
            self.names.len() - 1
        });
        place as i32
    }

    /// The file, whose first block is the root.
    fn finish(self) -> Vec<u8> {
        let mut file = b"Gamebryo File Format, Version 20.2.0.7\n\x07\0\x02\x14\x01\x0c\0\0\0".to_vec();
        let number = |file: &mut Vec<u8>, number: usize| file.extend((number as u32).to_le_bytes());
        number(&mut file, self.blocks.len());
        number(&mut file, 130);
        // Four empty texts about who made it, each with its end.
        file.extend([1, 0, 1, 0, 1, 0, 1, 0]);
        file.extend((self.blocks.len() as u16).to_le_bytes());
        for (class, _) in &self.blocks {
            number(&mut file, class.len());
            file.extend(class.as_bytes());
        }
        (0..self.blocks.len() as u16).for_each(|class| file.extend(class.to_le_bytes()));
        self.blocks.iter().for_each(|(_, block)| number(&mut file, block.len()));
        number(&mut file, self.names.len());
        number(&mut file, self.names.iter().map(String::len).max().unwrap_or(0));
        for name in &self.names {
            text(&mut file, name);
        }
        number(&mut file, 0);
        self.blocks.iter().for_each(|(_, block)| file.extend(block));
        number(&mut file, 1);
        number(&mut file, 0);
        file
    }
}

fn text(file: &mut Vec<u8>, text: &str) {
    file.extend((text.len() as u32).to_le_bytes());
    file.extend(text.as_bytes());
}

fn numbers(file: &mut Vec<u8>, numbers: &[f32]) {
    file.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
}

fn one_of<'a>(all: &[&'a str], random: &mut Random) -> &'a str {
    all[random.below(all.len() as u32) as usize]
}

fn number(random: &mut Random, range: Range<f32>) -> f32 {
    range.start + (range.end - range.start) * random.below(4001) as f32 / 4000.0
}

/// A random turn, with the real part first.
fn turn(random: &mut Random) -> [f32; 4] {
    let turn = glam::Quat::from_euler(
        glam::EulerRot::XYZ,
        number(random, -3.0..3.0),
        number(random, -1.5..1.5),
        number(random, -3.0..3.0),
    );
    [turn.w, turn.x, turn.y, turn.z]
}

/// A mesh of nodes that hang on each other by chance. `has_places` says whether others find a place on it, and
/// `belongs` whether it says where it belongs itself.
///
/// `kinds` are those of its places, and a chain has all nodes in a row.
pub fn mesh(random: &mut Random, kinds: &[&str], [has_places, belongs, is_chain]: [bool; 3]) -> Vec<u8> {
    let mut writer = Writer::default();
    let count = 1 + random.below(7) as usize + if is_chain { 3 } else { 0 };
    let parents: Vec<usize> = (1..count)
        // Three in a row are there often, as pistons need them.
        .map(|node| if is_chain || random.below(2) == 0 { node - 1 } else { random.below(node as u32) as usize })
        .collect();
    // Places can also be on a node below the root.
    let owner = if random.below(3) == 0 { random.below(count as u32) as usize } else { 0 };
    let extra: Vec<i32> =
        (0..usize::from(has_places) + usize::from(belongs)).map(|place| (count + place) as i32).collect();
    for node in 0..count {
        let name = if node == 0 { "Root" } else { one_of(&NODES, random) };
        let name = writer.name(name);
        let mut block = name.to_le_bytes().to_vec();
        let mine: Vec<i32> = match node {
            // Only the root says where it belongs.
            0 => extra.iter().copied().filter(|&block| owner == 0 || block != count as i32 || !has_places).collect(),
            _ if node == owner && has_places => vec![count as i32],
            _ => Vec::new(),
        };
        block.extend((mine.len() as u32).to_le_bytes());
        mine.iter().for_each(|extra| block.extend(extra.to_le_bytes()));
        block.extend((-1_i32).to_le_bytes());
        // Some are hidden.
        block.extend((0xe_u32 | u32::from(random.below(5) == 0)).to_le_bytes());
        numbers(&mut block, &[(); 3].map(|()| number(random, -50.0..50.0)));
        let [w, x, y, z] = turn(random);
        let rotation = glam::Mat3::from_quat(glam::Quat::from_xyzw(x, y, z, w));
        numbers(&mut block, &rotation.transpose().to_cols_array());
        numbers(&mut block, &[number(random, 0.5..2.0)]);
        block.extend((-1_i32).to_le_bytes());
        let children: Vec<usize> = (1..count).filter(|&child| parents[child - 1] == node).collect();
        // A place can be free. One without any is no good for pistons: the game looks at the first one.
        let free = random.below(4) == 0 || children.is_empty();
        block.extend(((children.len() + usize::from(free)) as u32).to_le_bytes());
        if free {
            block.extend((-1_i32).to_le_bytes());
        }
        children.iter().for_each(|&child| block.extend((child as i32).to_le_bytes()));
        writer.blocks.push(("NiNode", block));
    }
    if has_places {
        let mut block = writer.name("CPA").to_le_bytes().to_vec();
        let count = 1 + random.below(6);
        block.extend(count.to_le_bytes());
        for _ in 0..count {
            text(&mut block, if random.below(4) == 0 { "" } else { one_of(&NODES, random) });
            text(&mut block, &format!("{}{}", one_of(&["P-", "p-"], random), one_of(kinds, random)));
            numbers(&mut block, &turn(random));
            numbers(&mut block, &[(); 3].map(|()| number(random, -20.0..20.0)));
            numbers(&mut block, &[number(random, 0.5..1.5)]);
        }
        writer.blocks.push(("BSConnectPoint::Parents", block));
    }
    if belongs {
        let mut block = writer.name("CPT").to_le_bytes().to_vec();
        block.push(u8::from(random.below(3) == 0));
        let count = 1 + random.below(3);
        block.extend(count.to_le_bytes());
        for _ in 0..count {
            text(&mut block, &format!("C-{}", one_of(kinds, random)));
        }
        writer.blocks.push(("BSConnectPoint::Children", block));
    }
    writer.finish()
}

/// The controller of a piston in the game, if an object has one.
fn piston_of(object: SceneObject<'_>) -> Option<Address> {
    const COLLISION: usize = 0x100;
    Some(read::<Address>(object.address(), COLLISION)).filter(|&piston| piston != 0)
}

/// Whether the game could hang a part on something that hangs on it already, and then never come to an end. That needs
/// one that came before it and is below it, and that it finds no place on the thing itself.
fn may_hang_on_itself(whole: &Whole) -> bool {
    let root = whole.mesh.roots[0].0.unwrap();
    let on_thing = extra::below(&whole.mesh, root);
    let first_others = whole.pieces.iter().map(|piece| piece.blocks.start).min().unwrap_or(0);
    (0..whole.pieces.len()).any(|number| {
        let part = whole.pieces[number].blocks.start;
        let below = extra::below(&whole.mesh, part);
        let parent =
            whole.mesh.blocks.iter().position(|block| {
                block.node().is_some_and(|node| node.children.iter().any(|child| child.0 == Some(part)))
            });
        let belongs_to_thing = on_thing.contains(&part) && parent.is_some_and(|parent| parent < first_others);
        !(belongs_to_thing && whole.pieces[number].is_attached)
            && whole.pieces[..number].iter().any(|other| below.contains(&other.blocks.start))
    })
}

/// Five parts with different meshes. Any will do, as their meshes are made up.
pub fn some_parts() -> Vec<Link<Part>> {
    let mut parts: Vec<Link<Part>> = Vec::new();
    for part in FORMS.parts.iter() {
        let path = |part: &Part| part.model.model.path.clone().filter(|path| !path.is_empty());
        let Some(own) = path(&part.data) else { continue };
        if parts.len() < 5 && parts.iter().all(|&other| path(&FORMS.get(other).unwrap().data).as_ref() != Some(&own)) {
            parts.push(Link::new(part.id));
        }
    }
    parts
}

#[test]
#[ignore = "needs the game's executable and files"]
fn made_up_parts_find_the_same_places() {
    const ROUNDS: u32 = 4000;
    let game = original::ready();
    let mut random = Random::new(11);
    let parts = some_parts();
    let (mut attached, mut circles) = (0, 0);
    for round in 0..ROUNDS {
        let base = mesh(&mut random, &KINDS, [true, false, false]);
        let mut assembly = Assembly::default();
        for &part in &parts[..1 + random.below(5) as usize] {
            let belongs = random.below(8) != 0;
            // One that says nothing ends on the last part, and so must have no places itself.
            let has_places = belongs && random.below(3) != 0;
            let path = FORMS.get(part).unwrap().data.model.model.path.as_deref().unwrap();
            make_up(path, mesh(&mut random, &KINDS, [has_places, belongs, false]));
            let index = if random.below(2) == 0 { 0 } else { random.below(4) as u8 };
            assembly.parts.push(Attached { part, index, rank: 1, is_disabled: random.below(6) == 0 });
        }
        let paint = Paint::default();
        let thing =
            Thing { assembly: &assembly, paint, additions: None, viewer: Viewer::Anybody, order: Order::ThingLast };
        let ours = put_together(Nif::read(&base).unwrap(), &thing, &FORMS, &Owned).unwrap();
        if may_hang_on_itself(&ours) {
            circles += 1;
            continue;
        }
        let (theirs, count) = original::put_together(&game, &base, &thing, &[]);
        assert_eq!(ours.pieces.iter().filter(|piece| piece.is_attached).count(), count as usize, "round {round}");
        attached += count;
        compare(&ours, theirs).unwrap_or_else(|problem| panic!("round {round}: {problem}"));
    }
    forget_made_up();
    println!("{attached} parts, {circles} things left out");
    assert!(attached > 5000 && circles < ROUNDS / 3, "{attached} {circles}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn pistons_point_at_the_same() {
    /// Fields of `BSPistonController`.
    const LENGTHS: usize = 0x28;
    const IS_ON: usize = 0x30;
    const ROUNDS: u32 = 1000;
    const PLACES: [&str; 4] = ["PistonA", "PistonA|0", "PistonATarget", "PistonATarget|0"];
    let game = original::ready();
    let mut random = Random::new(12);
    let part = some_parts()[0];
    let path = FORMS.get(part).unwrap().data.model.model.path.as_deref().unwrap();
    let mut pistons = 0;
    for round in 0..ROUNDS {
        let base = mesh(&mut random, &PLACES, [true, false, false]);
        make_up(path, mesh(&mut random, &PLACES[..2], [false, true, true]));
        let index = random.below(3) as u8;
        let attached = Attached { part, index, rank: 1, is_disabled: false };
        let assembly = Assembly { parts: vec![attached], ..Assembly::default() };
        let paint = Paint::default();
        let thing =
            Thing { assembly: &assembly, paint, additions: None, viewer: Viewer::Anybody, order: Order::ThingLast };
        let ours = put_together(Nif::read(&base).unwrap(), &thing, &FORMS, &Owned).unwrap();
        let (theirs, _) = original::put_together(&game, &base, &thing, &[]);
        let found = compare(&ours, theirs).unwrap_or_else(|problem| panic!("round {round}: {problem}"));
        // They point at the same, wherever the whole is.
        let whole = Transform {
            translation: glam::Vec3::new(3.0, -7.0, 20.0),
            rotation: glam::Mat3::from_rotation_z(0.3),
            scale: 1.0,
        };
        theirs.place(&whole);
        theirs.update(None);
        let mut moved = ours.mesh.clone();
        moved.blocks[found.pairs[0].0].placed_mut().unwrap().transform = whole;
        let (mut working, mut broken) = (Vec::new(), 0);
        for &(block, object) in &found.pairs {
            let Some(controller) = piston_of(object) else { continue };
            let is_on: bool = read(controller, IS_ON);
            let piston: Option<&Piston> = ours.pistons.iter().find(|piston| piston.nodes[0] == block);
            assert_eq!(piston.is_some(), is_on, "round {round}");
            let Some(piston) = piston else {
                broken += 1;
                continue;
            };
            assert_eq!(piston.lengths, read::<[f32; 2]>(controller, LENGTHS), "round {round}");
            working.push((piston, controller));
        }
        assert_eq!(working.len(), ours.pistons.len(), "round {round}");
        // With more than one, each would move the others, and one that points at itself moves each time. One that is
        // broken keeps what is below it from its place in the game.
        if let [(piston, controller)] = working[..]
            && broken == 0
            && !extra::below(&ours.mesh, piston.nodes[0]).contains(&piston.target)
        {
            pistons += 1;
            let places = f4_scene::mesh::places(&moved, &Transform::IDENTITY);
            piston.apply(&mut moved, &places);
            call!(game, 0x1_41dc_e7b0, fn(Address, Address), controller, zeros(0x40));
            for &node in &piston.nodes {
                let object = found.pairs.iter().find(|(block, _)| *block == node).unwrap().1;
                let (ours, theirs) = (moved.blocks[node].placed().unwrap().transform, place(object));
                let is_same = is_same_place(&ours, &theirs)
                    || ours.translation.abs_diff_eq(theirs.translation, 2e-3)
                        && ours.rotation.abs_diff_eq(theirs.rotation, 2e-4);
                assert!(is_same, "round {round}: {ours:?} {theirs:?}");
            }
        }
    }
    forget_made_up();
    println!("{pistons} pistons");
    assert!(pistons > 100, "{pistons}");
}
