//! What only the editor asks for, compared with the functions that are still in the game.

use std::{cell::Cell, ffi::c_void};

use f4_animation::{
    pose::Placement,
    speeds::stances::{Directions, Hold, Joint, Posture, Stance, Stances},
};
use f4_core::random::Random;
use f4_formats::plugin::{GroupKind, Tag};
use f4_forms::{FormId, land::Land};
use f4_oracle::game::game;
use glam::{Quat, Vec3};

use super::{
    describe::{make_form, write},
    original::{get, memory},
};

fn bones(random: &mut Random) -> Vec<Placement> {
    let count = random.below(5);
    let number = |random: &mut Random, most| random.between(-most, most);
    let bone = |random: &mut Random| Placement {
        translation: Vec3::from_array([(); 3].map(|()| number(random, 50.0))),
        rotation: Quat::from_array([(); 4].map(|()| number(random, 1.0))).normalize(),
        scale: Vec3::splat(random.between(0.5, 2.0)),
    };
    (0..count).map(|_| bone(random)).collect()
}

/// Writes bones as an `AnimationBoneTransformData`: a list of `hkQsTransformf`, and the name of a bone.
fn write_bones(object: usize, bones: &[Placement]) {
    const SIZE: usize = 0x30;
    let list = memory(SIZE * bones.len().max(1));
    for (number, bone) in bones.iter().enumerate() {
        write(list, number * SIZE, bone.translation.to_array());
        write(list, number * SIZE + 0x10, bone.rotation.to_array());
        write(list, number * SIZE + 0x20, bone.scale.to_array());
    }
    write(object, 0, list);
    write(object, 0x10, bones.len() as u32);
}

/// Compares a joint with one of the game: a rotation that begins with its real part, if it has one, and a place.
fn same(ours: &Joint, theirs: usize, is_turned: bool) {
    /// Rotations are multiplied in another order of sums, and a chain has up to four of them. So are then the places
    /// behind them.
    const NEAR: f32 = 1e-6;
    let [x, y, z, w] = ours.rotation.to_array();
    if is_turned {
        let theirs: [f32; 4] = get(theirs, 0);
        assert!([w, x, y, z].iter().zip(theirs).all(|(ours, theirs)| (ours - theirs).abs() < NEAR));
    }
    let place = Vec3::from_array(get(theirs, if is_turned { 0x10 } else { 0 }));
    let largest = place.abs().max_element().max(100.0);
    assert!((ours.translation - place).abs().max_element() < largest * NEAR, "{ours:?} {place}");
}

/// The two kinds of `AnimationStanceData`: with places that are turned, and with plain ones.
struct Kind {
    is_turned: bool,
    add_body: usize,
    add_shot: usize,
    set_direction: usize,
    /// How large a place, a body and a shot are, and where a shot has its grid.
    joint: usize,
    body: usize,
    shot: usize,
    grid: usize,
}

const KINDS: [Kind; 2] = [
    Kind {
        is_turned: true,
        add_body: 0x1_416b_0840,
        add_shot: 0x1_416b_0590,
        set_direction: 0x1_416b_0650,
        joint: 0x1c,
        body: 0x58,
        shot: 0x40,
        grid: 0x38,
    },
    Kind {
        is_turned: false,
        add_body: 0x1_416b_0890,
        add_shot: 0x1_416b_0680,
        set_direction: 0x1_416b_0740,
        joint: 0xc,
        body: 0x28,
        shot: 0x30,
        grid: 0x28,
    },
];

/// Stances that are made of bones have the same places.
#[test]
#[ignore = "needs the game's executable"]
fn stances_are_made_the_same() {
    /// Where the data has its lists of bodies and shots, and where a list has its count.
    const BODIES: usize = 0x10;
    const SHOTS: usize = 0x28;
    const COUNT: usize = 0x10;
    const BONES: usize = 0x20;

    let _game = game();
    let mut random = Random::new(8);
    let (mut joints, mut refused) = (0, 0);
    for round in 0..200 {
        let kind = &KINDS[round % 2];
        let (mut ours, theirs) = (Stances::default(), memory(0x40));
        let any_stance = |random: &mut Random| Stance {
            posture: [Posture::Normal, Posture::Sneaking, Posture::LowCover, Posture::HighCover]
                [random.below(4) as usize],
            is_sighted: random.below(2) == 0,
        };
        let number = |stance: Stance| stance.posture as u32 | u32::from(stance.is_sighted) << 8;
        let mut stances = Vec::new();
        for _ in 0..random.below(5) {
            let stance = any_stance(&mut random);
            let chains = [(); 3].map(|()| bones(&mut random));
            let data = memory(3 * BONES);
            chains.iter().enumerate().for_each(|(place, bones)| write_bones(data + place * BONES, bones));
            // The game would have both, and only ever find the first one.
            if !stances.contains(&stance) {
                stances.push(stance);
                call!(kind.add_body, theirs, number(stance), data => usize);
            }
            ours.add_body(stance, chains.each_ref().map(Vec::as_slice));
        }
        assert_eq!(get::<u32>(theirs, BODIES + COUNT) as usize, stances.len());
        for (place, &stance) in stances.iter().enumerate() {
            let body = ours.body(stance).unwrap();
            let there = get::<usize>(theirs, BODIES) + place * kind.body;
            assert_eq!(get::<u32>(there, 0), number(stance));
            for (place, joint) in [body.head, body.torso, body.aim].iter().enumerate() {
                same(joint, there + 4 + place * kind.joint, kind.is_turned);
                joints += 1;
            }
        }

        let mut shots = Vec::new();
        for _ in 0..random.below(6) {
            let stance = any_stance(&mut random);
            let hold = Hold { attack: random.below(2) as u8, place: random.below(2) as u8 };
            let key = u32::from(hold.attack) << 16 | u32::from(hold.place) << 24 | number(stance);
            let ahead = bones(&mut random);
            let angle = |random: &mut Random| [(); 2].map(|()| random.between(-90.0, 90.0));
            let directions = Directions {
                size: [(); 2].map(|()| 1 + random.below(4) as u8),
                start: angle(&mut random),
                step: angle(&mut random),
            };
            let data = memory(BONES);
            write_bones(data, &ahead);
            let Directions { size, start, step } = &directions;
            let index = call!(
                kind.add_shot, theirs, key, data, size.as_ptr(), start.as_ptr(), step.as_ptr() => u32
            );
            let is_new = ours.add_shot(stance, hold, &ahead, directions);
            assert_eq!(is_new, index != u32::MAX);
            if !is_new {
                refused += 1;
                continue;
            }
            shots.push((stance, hold, directions));
            for _ in 0..random.below(12) {
                let direction = directions.size.map(|size| random.below(size.into()) as u8);
                let bones = bones(&mut random);
                let data = memory(BONES);
                write_bones(data, &bones);
                call!(kind.set_direction, theirs, index, direction.as_ptr(), data => usize);
                let has_grid = directions.size != [1, 1];
                assert_eq!(ours.set_direction(stance, hold, direction, &bones), has_grid);
            }
            assert!(!ours.set_direction(stance, hold, directions.size, &ahead));
        }
        for (place, &(stance, hold, directions)) in shots.iter().enumerate() {
            let shot = ours.shot(stance, hold).unwrap();
            let there = get::<usize>(theirs, SHOTS) + place * kind.shot;
            same(&shot.ahead, there + 8, kind.is_turned);
            let size = there + 8 + kind.joint;
            assert_eq!(get::<[u8; 2]>(size, 0), directions.size);
            let angles = [directions.start, directions.step].concat();
            let angles: Vec<_> = angles.iter().map(|angle| angle.to_bits()).collect();
            assert_eq!(angles, get::<[u32; 4]>(size, 4));
            let Some(grid) = &shot.grid else { continue };
            assert_eq!((grid.size, grid.start, grid.step), (directions.size, directions.start, directions.step));
            let places = get::<usize>(there, kind.grid);
            for (place, joint) in grid.joints.iter().enumerate() {
                same(joint, places + place * kind.joint, kind.is_turned);
                joints += 1;
            }
        }
    }
    println!("{joints} places, {refused} weapons were there already");
    assert!(joints > 2_000 && refused > 20);
}

/// The header of a group as the original has it: its tag, size, label and kind, and its version.
fn header(tag: u32, kind: GroupKind) -> usize {
    let (number, label) = match kind {
        GroupKind::Type(Tag(letters)) => (0, u32::from_le_bytes(letters)),
        GroupKind::World(id) => (1, id),
        GroupKind::InteriorBlock(digit) => (2, digit),
        GroupKind::InteriorSubBlock(digit) => (3, digit),
        GroupKind::ExteriorBlock { x, y } => (4, place(x, y)),
        GroupKind::ExteriorSubBlock { x, y } => (5, place(x, y)),
        GroupKind::Cell(id) => (6, id),
        GroupKind::Topic(id) => (7, id),
        GroupKind::CellPersistent(id) => (8, id),
        GroupKind::CellTemporary(id) => (9, id),
        GroupKind::Quest(id) => (10, id),
    };
    let header = memory(0x18);
    write(header, 0, tag);
    write(header, 8, label);
    write(header, 0xc, number);
    header
}

fn place(x: i16, y: i16) -> u32 {
    u32::from(x.cast_unsigned()) << 16 | u32::from(y.cast_unsigned())
}

thread_local! {
    /// The label of the group that the record of the cell is in.
    static SUB_BLOCK: Cell<u32> = const { Cell::new(0) };
}

/// Stands in for `TESObjectCELL::GetGroupSubBlockKey`.
extern "win64" fn sub_block(_: usize) -> u32 {
    SUB_BLOCK.get()
}

/// Whether the made-up cell is in a group: by its label.
fn has_cell(label: u32) -> bool {
    label % 3 == 0
}

/// Stands in for `BelongsInGroup` of the cell.
extern "win64" fn cell_belongs(_: usize, group: usize, counts_outer: bool) -> bool {
    assert!(counts_outer);
    has_cell(get(group, 8))
}

/// Where land belongs in a plugin.
#[test]
#[ignore = "needs the game's executable"]
fn land_is_in_the_same_groups() {
    const BELONGS: usize = 0x1_4039_d030;
    const NEXT: usize = 0x1_4039_d0a0;
    /// Where the game has the letters `GRUP`.
    const TAG: usize = 0x1_436d_6810;
    /// Where land has its cell, and where a form has the function that tells where it belongs.
    const PARENT: usize = 0x30;
    const CELL_BELONGS: usize = 0x1b8;

    let mut game = game();
    // SAFETY: the stand-in has the signature of the original.
    unsafe { game.replace(0x1_403a_e7b0, sub_block as *const c_void) };
    let tag: u32 = get(TAG, 0);
    assert_eq!(tag.to_le_bytes(), *b"GRUP");
    let mut random = Random::new(2);
    let (mut inside, mut steps) = (0, 0);
    for _ in 0..20_000 {
        let number = 0x0100_0800 + random.below(3);
        let cell = make_form(number, 0, "");
        write(get::<usize>(cell, 0), CELL_BELONGS, cell_belongs as *const c_void);
        let land = memory(0x40);
        write(land, PARENT, cell);
        // The same cell, one of another plugin with the same own number, and others.
        let id = [number, number ^ 0x0500_0000, number + 1][random.below(3) as usize];
        let (x, y) = (random.below(4) as i16 - 2, random.below(4) as i16 - 2);
        let groups = [
            GroupKind::Type(Tag(*b"CELL")),
            GroupKind::World(id),
            GroupKind::InteriorBlock(random.below(10)),
            GroupKind::InteriorSubBlock(random.below(10)),
            GroupKind::ExteriorBlock { x, y },
            GroupKind::ExteriorSubBlock { x, y },
            GroupKind::Cell(id),
            GroupKind::Topic(id),
            GroupKind::CellPersistent(id),
            GroupKind::CellTemporary(id),
            GroupKind::Quest(id),
        ];
        let group = groups[random.below(11) as usize];
        let theirs = header(tag, group);
        let label = get::<u32>(theirs, 8);

        let counts_outer = random.below(2) == 0;
        let is_in = Land::belongs_in(FormId(number), group, counts_outer, |_| has_cell(label));
        assert_eq!(is_in, call!(BELONGS, land, theirs, counts_outer => bool), "{group:?} {counts_outer}");
        inside += usize::from(is_in);

        let own = if random.below(2) == 0 { group } else { GroupKind::InteriorSubBlock(11) };
        SUB_BLOCK.set(get(header(tag, own), 8));
        let made = memory(0x18);
        // Something that has to go away.
        write(made, 0, 7_u32);
        call!(NEXT, land, made, theirs => usize);
        let next = Land::next_group(FormId(number), own, group);
        let wanted = next.map_or(0, |next| header(tag, next));
        if wanted == 0 {
            assert_eq!(get::<u32>(made, 0), 0, "{group:?}");
        } else {
            assert_eq!(get::<[u32; 4]>(made, 0), get::<[u32; 4]>(wanted, 0), "{group:?}");
            steps += 1;
        }
    }
    println!("{inside} are in the group, {steps} groups were made");
    assert!(inside > 1_000 && steps > 500);
}
