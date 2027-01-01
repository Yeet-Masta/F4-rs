//! Skeletons and animations of the owner's files, compared with the game's own Havok.
//!
//! # How near the two have to be
//!
//! The results cannot have the same bits. Where the original divides or takes a root, it starts from an estimate of the
//! processor (`rcpps` and `rsqrtps`), which makers of processors do differently. The Rust divides, so it gives the same
//! everywhere. What follows from this:
//!
//! - **The fourth part of a packed rotation** comes from a root that the original does not improve: it is off by up to
//!   1.5 / 4096 of itself. [`packed_rotations_are_the_same`] shows that this is the only difference.
//!   Then the other tests let the game unpack rotations with our code, so that they can look at all the rest closely.
//! - **The time** in frames is off by a few parts in 2^23. Where something moves fast, or where one block of an animation
//!   ends and the next begins, this can be seen. So the game has to be between what we have just before and just after.
//! - **All else** is off by a few units in the last place of the largest number that took part.

use std::{
    ffi::c_void,
    hint,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

use f4_animation::{Animation, Contents, Cut, Layer, Placement, Pose, Skeleton, Slot, animation::packed::Packing};
use f4_core::{maths::Transform, name::Name, random::Random};
use f4_formats::{
    hkx::Packfile,
    nif::{Block, Nif},
};
use f4_oracle::{
    data::{archives, each, path_of},
    game::{Game, game},
    havok::{GameAnimation, GameSkeleton, Havok},
};
use glam::{Quat, Vec3, Vec4};

/// The largest part of a number by which the processor's estimate of a root is off.
const ROOT_ESTIMATE: f32 = 1.5 / 4096.0;
/// The same for a time in frames, after the original has improved the estimate.
const TIME_ESTIMATE: f32 = 4.0 / (1 << 23) as f32;
/// A time, just before it and just after it, as parts of it.
const NEARBY: [f32; 3] = [1.0, 1.0 - TIME_ESTIMATE, 1.0 + TIME_ESTIMATE];
/// How much numbers around 1 may differ from rounding alone.
const ROUNDING: f32 = 2e-6;

/// Calls `check` with every Havok file of the game and its add-ons that has one of `classes`.
fn each_file(classes: &[&str], mut check: impl FnMut(&str, &[u8])) {
    for (path, archive) in &archives() {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if !(name.starts_with("Fallout4 - ") || name.starts_with("DLC")) {
            continue;
        }
        for entry in archive.entries().iter().filter(|entry| is_havok(path_of(entry))) {
            let data = archive.read(entry).unwrap();
            if Packfile::read(&data).unwrap().objects().any(|object| classes.contains(&object.class_name())) {
                check(path_of(entry), &data);
            }
        }
    }
}

fn is_havok(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".hkx")
}

fn read(data: &[u8]) -> Contents {
    Contents::read(&Packfile::read(data).unwrap()).unwrap()
}

/// Both versions of the animation in each file.
fn each_animation(havok: Havok, mut check: impl FnMut(&str, &Animation, GameAnimation)) {
    each_file(&["hkaAnimationBinding"], |path, data| {
        let ours = read(data).animations;
        let theirs = havok.load_animations(data).animations();
        assert_eq!(ours.len(), theirs.len(), "{path}");
        for (ours, theirs) in ours.iter().zip(theirs) {
            check(path, ours, theirs);
        }
    });
}

/// The parts of a placement in a row.
fn parts(place: &Placement) -> [f32; 10] {
    let Placement { translation: t, rotation: r, scale: s } = place;
    [t.x, t.y, t.z, r.x, r.y, r.z, r.w, s.x, s.y, s.z]
}

/// By how much the parts of a placement may differ.
#[derive(Clone, Copy, Debug)]
struct Tolerance {
    /// In the game's units, if nothing is farther away than one.
    translation: f32,
    rotation: f32,
    /// For things of the usual size.
    scale: f32,
}

/// What rounding does. Translations are mixed from numbers of up to a hundred or so, also if the result is near 0.
const ROUNDED: Tolerance = Tolerance { translation: 50.0 * ROUNDING, rotation: ROUNDING, scale: ROUNDING };

/// What rounding does if the numbers are not larger than the results.
const MIXED: Tolerance = Tolerance { translation: ROUNDING, ..ROUNDED };

/// Checks that every part of `theirs` is between the smallest and the largest of `ours`, or as near as it says.
fn is_between(ours: &[&Placement], theirs: &Placement, tolerance: &Tolerance) -> bool {
    let size = |vector: fn(&Placement) -> Vec3| ours.iter().map(|place| vector(place).length()).fold(1.0, f32::max);
    let translation = tolerance.translation * size(|place| place.translation);
    let scale = tolerance.scale * size(|place| place.scale);
    let limits = ours.iter().map(|place| parts(place));
    let low = limits.clone().reduce(|a, b| std::array::from_fn(|part| a[part].min(b[part]))).unwrap();
    let high = limits.reduce(|a, b| std::array::from_fn(|part| a[part].max(b[part]))).unwrap();
    parts(theirs).iter().enumerate().all(|(part, &value)| {
        let tolerance = match part {
            0..3 => translation,
            3..7 => tolerance.rotation,
            _ => scale,
        };
        // At a peak of a curve, a time just before or after it never gives the value of the game, which rounds the time
        // once more.
        let off = tolerance + (high[part] - low[part]);
        (low[part] - off..=high[part] + off).contains(&value)
    })
}

/// Compares places that are made of the same numbers.
fn assert_near(ours: &[Placement], theirs: &[Placement], tolerance: &Tolerance, what: impl Fn() -> String) {
    assert_eq!(ours.len(), theirs.len(), "{}", what());
    for (index, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
        assert!(is_between(&[ours], theirs, tolerance), "{}, {index}: {ours:?}, not {theirs:?}", what());
    }
}

/// Times at which animations are compared: both ends, beyond them, on a frame, and between two.
fn times(random: &mut Random, duration: f32) -> [f32; 8] {
    let frame = (random.unit() * duration * 30.0).floor() / 30.0;
    let [a, b] = [(); 2].map(|()| random.unit() * duration);
    [0.0, duration, duration * 1.5 + 1.0, -0.1, frame, duration / 2.0, a, b]
}

/// Each packing with the address of the function that unpacks it.
const UNPACKERS: [(Packing, usize); 6] = [
    (Packing::Angles, 0x1_41fb_f6d0),
    (Packing::Three12, 0x1_41fb_fa10),
    (Packing::Three15, 0x1_41fb_fc40),
    (Packing::Three7, 0x1_41fb_f580),
    (Packing::Four4, 0x1_41fb_f4e0),
    (Packing::Whole, 0x1_41fb_fda0),
];

#[test]
#[ignore = "needs the game's executable"]
fn packed_rotations_are_the_same() {
    type Unpack = unsafe extern "win64" fn(*const u8, *mut Vec4);
    let game = game();
    let mut random = Random::new(1);
    for (packing, address) in UNPACKERS {
        for _ in 0..200_000 {
            let mut bytes = random_rotation(&mut random, packing);
            let ours = packing.unpack(&bytes).to_array();
            let mut theirs = Vec4::ZERO;
            bytes.resize(16, 0);
            // SAFETY: the signature of the six functions, which read at most 16 bytes.
            unsafe { game.function::<Unpack>(address)(bytes.as_ptr(), &raw mut theirs) };

            let off: [f32; 4] = std::array::from_fn(|part| (ours[part] - theirs[part]).abs());
            let is_same = match packing {
                Packing::Whole => off == [0.0; 4],
                Packing::Four4 => off.iter().all(|&off| off <= ROUNDING),
                // One angle comes from an estimate, and so does how long the axis is.
                Packing::Angles => off.iter().all(|&off| off <= 3.0 * ROOT_ESTIMATE),
                // Three parts are stored, and only the fourth comes from a root.
                Packing::Three12 | Packing::Three15 | Packing::Three7 => {
                    let mut parts: Vec<_> = (0..4).collect();
                    parts.sort_by(|&a, &b| off[a].total_cmp(&off[b]));
                    // Little is left for a root near 0, so that rounding counts there: squares are compared.
                    let [ours, theirs] = [ours[parts[3]], theirs[parts[3]]].map(|root| root * root.abs());
                    off[parts[2]] <= 1e-7 && (ours - theirs).abs() <= 2.0 * ROOT_ESTIMATE * ours.abs() + ROUNDING
                }
            };
            assert!(is_same, "{packing:?} {bytes:x?}: {ours:?}, not {theirs:?}");
        }
    }
}

/// The bytes of any rotation, as a file can have it.
fn random_rotation(random: &mut Random, packing: Packing) -> Vec<u8> {
    if packing == Packing::Whole {
        return any_rotation(random).to_array().into_iter().flat_map(f32::to_le_bytes).collect();
    }
    let mut bytes: Vec<_> = (0..packing.size()).map(|_| random.number() as u8).collect();
    if packing == Packing::Four4 && bytes == [0x77; 2] {
        // For four zeros, the game divides 0 by 0.
        bytes[0] = 0;
    }
    bytes
}

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

fn any_rotation(random: &mut Random) -> Quat {
    Quat::from_scaled_axis(any_vector(random) * 3.0)
}

fn any_pose(random: &mut Random, bones: usize) -> Pose {
    let mut place = || Placement {
        translation: any_vector(random) * 50.0,
        rotation: any_rotation(random),
        scale: any_vector(random) * 0.5 + Vec3::ONE,
    };
    Pose { bones: (0..bones).map(|_| place()).collect() }
}

/// Checks an animation at some times. Returns how many placements were compared.
fn compare(path: &str, ours: &Animation, theirs: GameAnimation, random: &mut Random, tolerance: &Tolerance) -> usize {
    let mut compared = 0;
    for time in times(random, ours.duration()) {
        let near = NEARBY.map(|part| ours.tracks(time * part));
        let (tracks, numbers) = theirs.tracks(time);
        assert_eq!(near[0].len(), tracks.len(), "{path}");
        for (index, theirs) in tracks.iter().enumerate() {
            let ours = near.each_ref().map(|tracks| &tracks[index]);
            assert!(is_between(&ours, theirs, tolerance), "{path} at {time}, track {index}: {ours:?}, not {theirs:?}");
        }
        let own_numbers = ours.numbers(time);
        assert_eq!(own_numbers.len(), numbers.len(), "{path}");
        for (ours, theirs) in own_numbers.into_iter().zip(numbers) {
            assert!((ours - theirs).abs() <= 1e-5 * ours.abs().max(1.0), "{path} at {time}: {ours}, not {theirs}");
        }
        compared += tracks.len();
    }
    compared
}

/// Every animation, without any change to the game's code.
#[test]
#[ignore = "needs the game's executable and files"]
fn every_animation_gives_the_same_poses() {
    /// Only rotations have packed parts. Up to four of them are mixed, whose weights add up to 1.
    const TOLERANCE: Tolerance = Tolerance { rotation: ROOT_ESTIMATE + ROUNDING, ..ROUNDED };
    let game = game();
    let mut random = Random::new(2);
    let (mut animations, mut placements) = (0, 0);
    each_animation(game.havok(), |path, ours, theirs| {
        animations += 1;
        placements += compare(path, ours, theirs, &mut random, &TOLERANCE);
    });
    println!("{placements} placements");
    assert_eq!(animations, 16_147);
}

/// Every animation again, but the game unpacks rotations with our code, so that the rest can be compared closely.
#[test]
#[ignore = "needs the game's executable and files"]
fn every_animation_gives_the_same_poses_with_exact_roots() {
    let mut game = game();
    let mut random = Random::new(3);
    let (mut three_12, mut three_15) = (0, 0);
    let mut sample = |game: &Game, packing: Packing, animations: &mut usize| {
        each_file(&["hkaAnimationBinding"], |path, data| {
            if packings(data).iter().all(|&used| used == packing) {
                let theirs = game.havok().load_animations(data).animations();
                for (ours, theirs) in read(data).animations.iter().zip(theirs) {
                    *animations += 1;
                    compare(path, ours, theirs, &mut random, &ROUNDED);
                }
            }
        });
    };
    // SAFETY: both have the signature of the function that they replace.
    unsafe {
        game.with_replaced(UNPACKERS[1].1, unpack_three_12 as *const c_void, |game| {
            sample(game, Packing::Three12, &mut three_12);
        });
        game.with_replaced(UNPACKERS[2].1, unpack_three_15 as *const c_void, |game| {
            sample(game, Packing::Three15, &mut three_15);
        });
    }
    println!("{three_12} with 12 bits, {three_15} with 15");
    // Those without loss have no packed rotations, and are in both.
    assert_eq!(three_12 + three_15, 16_147 + 1_085);
}

/// Stands for `unpackSignedQuaternion40`.
unsafe extern "win64" fn unpack_three_12(packed: *const u8, rotation: *mut Vec4) {
    // SAFETY: as for the function that this replaces.
    unsafe { rotation.write(Packing::Three12.unpack(&*packed.cast::<[u8; 5]>()).into()) };
}

/// Stands for `unpackSignedQuaternion48`.
unsafe extern "win64" fn unpack_three_15(packed: *const u8, rotation: *mut Vec4) {
    // SAFETY: as for the function that this replaces.
    unsafe { rotation.write(Packing::Three15.unpack(&*packed.cast::<[u8; 6]>()).into()) };
}

/// How the tracks of the animation in a file store rotations, for the first block. None if it has no such tracks.
fn packings(data: &[u8]) -> Vec<Packing> {
    let file = Packfile::read(data).unwrap();
    let Some(object) = file.objects().find(|object| object.class_name() == "hkaSplineCompressedAnimation") else {
        return vec![];
    };
    let tracks = object.get("numberOfTransformTracks").unwrap().as_integer().unwrap();
    let data = object.get("data").unwrap().as_list().unwrap().bytes();
    let tracks = data.chunks(4).take(usize::try_from(tracks).unwrap());
    tracks.map(|track| Packing::new(track[0] >> 2 & 15).unwrap()).collect()
}

/// Curves of every degree, packing and precision, of which the game's files use only some. A file of the game gets other
/// curves, and both read it.
#[test]
#[ignore = "needs the game's executable and files"]
fn curves_of_all_kinds_give_the_same_poses() {
    /// Angles are made with two estimates, and nothing is unpacked with our code here. Scales are as large as
    /// translations.
    const TOLERANCE: Tolerance = Tolerance { rotation: 3.0 * ROOT_ESTIMATE, scale: ROUNDED.translation, ..ROUNDED };
    let file = archives()
        .iter()
        .find_map(|(_, archive)| {
            let entry = archive.find(r"Meshes\Actors\DLC03\Angler\Animations\Angler_AttackBite.hkx")?;
            Some(archive.read(entry).unwrap())
        })
        .expect("an animation of the game");
    let game = game();
    let mut random = Random::new(4);
    for _ in 0..300 {
        let mut file = file.clone();
        write_curves(&mut file, &mut random);
        let ours = read(&file).animations;
        let theirs = game.havok().load_animations(&file).animations();
        compare("made up", &ours[0], theirs[0], &mut random, &TOLERANCE);
    }
}

/// Writes other curves over those of the animation in a file, as many as there is room for.
fn write_curves(file: &mut [u8], random: &mut Random) {
    /// More than a track can need.
    const LARGEST: usize = 1000;

    let (place, size, tracks, header, frames) = {
        let packfile = Packfile::read(file).unwrap();
        let object = packfile.objects().find(|object| object.class_name() == "hkaSplineCompressedAnimation").unwrap();
        let number = |name| usize::try_from(object.get(name).unwrap().as_integer().unwrap()).unwrap();
        let data = object.get("data").unwrap().as_list().unwrap().bytes();
        let place = data.as_ptr() as usize - file.as_ptr() as usize;
        assert_eq!(number("numBlocks"), 1);
        (place, data.len(), number("numberOfTransformTracks"), number("maskAndQuantizationSize"), number("numFrames"))
    };
    let last_frame = u8::try_from(frames - 1).unwrap();
    let (mut kinds, mut curves) = (vec![], vec![]);
    for _ in 0..tracks {
        let (packing, precisions) = (random.below(6) as u8, [random.below(2) as u8, random.below(2) as u8]);
        kinds.push(precisions[0] | packing << 2 | precisions[1] << 6);
        if header + curves.len() + LARGEST > size {
            kinds.extend([0; 3]);
            continue;
        }
        // The fourth axis is not used. An axis that is fixed does not move, but a rotation can have bits for both.
        let [translation, rotation, scale] = std::array::from_fn(|_| random.number() as u8 & 0x77);
        let [translation, scale] = [translation, scale].map(|axes| axes & !(axes << 4));
        kinds.extend([translation, rotation, scale]);
        vector_curve(&mut curves, random, translation, precisions[0], last_frame);
        let packing = Packing::new(packing).unwrap();
        let points = if rotation & 0xf0 != 0 { knots(&mut curves, random, last_frame) } else { 1 };
        if rotation != 0 {
            align(&mut curves, packing.alignment());
            curves.extend((0..points).flat_map(|_| random_rotation(random, packing)));
        }
        align(&mut curves, 4);
        vector_curve(&mut curves, random, scale, precisions[1], last_frame);
    }
    let data = &mut file[place..place + size];
    data[..kinds.len()].copy_from_slice(&kinds);
    data[header..header + curves.len()].copy_from_slice(&curves);
}

fn align(bytes: &mut Vec<u8>, alignment: usize) {
    bytes.resize(bytes.len().next_multiple_of(alignment), 0xaa);
}

/// The count of points, the degree and the knots of any curve. Returns how many points it has.
fn knots(curves: &mut Vec<u8>, random: &mut Random, last_frame: u8) -> u16 {
    let degree = 1 + random.below(3) as u16;
    let inner = random.below(6) as u16;
    let points = degree + 1 + inner;
    curves.extend((points - 1).to_le_bytes());
    curves.push(degree as u8);
    let mut inner: Vec<_> = (0..inner).map(|_| 1 + random.below(u32::from(last_frame) - 1) as u8).collect();
    inner.sort_unstable();
    let ends = usize::from(degree) + 1;
    curves.extend([vec![0; ends], inner, vec![last_frame; ends]].concat());
    points
}

/// Any curve of up to three axes.
fn vector_curve(curves: &mut Vec<u8>, random: &mut Random, axes: u8, precision: u8, last_frame: u8) {
    if axes == 0 {
        return;
    }
    let points = if axes & 0xf0 != 0 { knots(curves, random, last_frame) } else { 0 };
    align(curves, 4);
    let mut moving = 0;
    for axis in 0..3 {
        let numbers = if axes >> axis & 1 == 1 {
            1
        } else if axes >> (axis + 4) & 1 == 1 {
            moving += 1;
            2
        } else {
            0
        };
        curves.extend((0..numbers).flat_map(|_| (random.signed_unit() * 100.0).to_le_bytes()));
    }
    align(curves, 2);
    let size = usize::from(points) * moving * usize::from(precision + 1);
    curves.extend((0..size).map(|_| random.number() as u8));
    align(curves, 4);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn actors_move_the_same_way() {
    let game = game();
    let mut random = Random::new(5);
    let mut moving = 0;
    each_animation(game.havok(), |path, ours, theirs| {
        let Some(motion) = ours.motion() else {
            assert!(theirs.motion_at(0.0).is_none(), "{path}");
            return;
        };
        moving += 1;
        let duration = motion.duration();
        for time in times(&mut random, duration) {
            let near = NEARBY.map(|part| motion.at(time * part));
            let place = theirs.motion_at(time).unwrap();
            assert!(is_between(&near.each_ref(), &place, &ROUNDED), "{path} at {time}: {near:?}, not {place:?}");

            let to = random.unit() * duration * 1.2 - 0.1;
            let loops = random.below(7) as i32 - 3;
            // The way can be much shorter than the numbers that it is the difference of.
            let reach = [time, to, duration].map(|time| motion.at(time).translation.length());
            let reach = (1.0 + loops.abs() as f32) * reach.into_iter().fold(1.0, f32::max);
            let looped = Tolerance {
                translation: ROUNDED.translation + ROUNDING * reach,
                rotation: 10.0 * ROUNDING,
                scale: 0.0,
            };
            let cut = Cut { start: random.unit() * duration * 0.6, end: random.unit() * duration * 0.6 };
            for cut in [Cut::default(), cut] {
                let near = NEARBY.map(|part| motion.between(time * part, to, loops, cut));
                let other = NEARBY.map(|part| motion.between(time, to * part, loops, cut));
                let way = theirs.motion_between(time, to, loops, cut).unwrap();
                let near: Vec<_> = near.iter().chain(&other).collect();
                assert!(
                    is_between(&near, &way, &looped),
                    "{path} from {time} to {to}, {loops} loops, {cut:?}: {near:?}, not {way:?}"
                );
            }
        }
    });
    assert_eq!(moving, 15_190);
}

/// The skeletons of the owner's files.
fn skeletons(havok: Havok, mut check: impl FnMut(&str, &Skeleton, GameSkeleton)) -> usize {
    let mut count = 0;
    each_file(&["hkaSkeleton"], |path, data| {
        let theirs = havok.load_animations(data).skeletons();
        let ours = read(data).skeletons;
        assert_eq!(ours.len(), theirs.len(), "{path}");
        for (ours, theirs) in ours.iter().zip(theirs) {
            count += 1;
            check(path, ours, theirs);
        }
    });
    count
}

#[test]
#[ignore = "needs the game's executable and files"]
fn bones_have_the_same_names() {
    let game = game();
    skeletons(game.havok(), |path, ours, theirs| {
        for bone in ours.bones() {
            for name in [bone.name.to_uppercase(), bone.name.to_lowercase()] {
                let found = ours.find(Name::new(&name));
                assert!(found.is_some() && found == theirs.find(&name), "{path}, {name}: {found:?}");
            }
        }
        assert_eq!((ours.find(Name::new("no such bone")), theirs.find("no such bone")), (None, None));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn bones_are_at_the_same_places_in_the_model() {
    /// What rounding does adds up from bone to bone, and with the distances.
    const TOLERANCE: Tolerance =
        Tolerance { translation: 20.0 * ROUNDING, rotation: 20.0 * ROUNDING, scale: 20.0 * ROUNDING };
    let game = game();
    let mut random = Random::new(6);
    let count = skeletons(game.havok(), |path, ours, theirs| {
        for pose in [ours.rest_pose(), any_pose(&mut random, ours.bones().len())] {
            let theirs = theirs.in_model(&pose.bones);
            assert_near(&pose.in_model(ours).bones, &theirs, &TOLERANCE, || path.into());
        }
    });
    assert_eq!(count, 284);
}

/// Ragdolls and cloth in meshes have skeletons too.
#[test]
#[ignore = "needs the game's files"]
fn skeletons_in_meshes_can_be_read() {
    let archives = archives();
    let names = ["Fallout4 - ", "DLC"];
    let own = archives.iter().filter(|(path, _)| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        names.iter().any(|start| name.starts_with(start))
    });
    let meshes: Vec<_> = own
        .flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)))
        .filter(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with(".nif"))
        .collect();
    let (count, bones) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each(&meshes, |(archive, entry)| {
        // The two meshes that cannot be read have a later version, which the game cannot read either.
        let Ok(mesh) = Nif::read(&archive.read(entry).unwrap()) else { return Ok(()) };
        for block in &mesh.blocks {
            let (Block::BhkRagdollSystem(system) | Block::BSClothExtraData(system)) = block else { continue };
            let file = Packfile::read(&system.data).map_err(|error| error.to_string())?;
            for object in file.objects().filter(|object| object.class_name() == "hkaSkeleton") {
                let skeleton = Skeleton::read(object).map_err(|error| format!("{}: {error}", path_of(entry)))?;
                count.fetch_add(1, Ordering::Relaxed);
                bones.fetch_add(skeleton.bones().len(), Ordering::Relaxed);
            }
        }
        Ok(())
    });
    println!("{bones:?} bones");
    assert_eq!(count.into_inner(), 600);
}

/// Which bone each track moves, for the animations where that is not simply the one with the same number, and for some
/// of the others. Skeletons with fewer bones than an animation has tracks are in it too.
#[test]
#[ignore = "needs the game's executable and files"]
fn tracks_move_the_same_bones() {
    /// One of this many where the numbers are the same.
    const STEP: usize = 50;
    let game = game();
    let havok = game.havok();
    let (mut smallest, mut largest) = (None::<Skeleton>, None::<Skeleton>);
    skeletons(havok, |_, skeleton, _| {
        let bones = skeleton.bones().len();
        if smallest.as_ref().is_none_or(|known| (2..known.bones().len()).contains(&bones)) {
            smallest = Some(skeleton.clone());
        }
        if largest.as_ref().is_none_or(|known| known.bones().len() < bones) {
            largest = Some(skeleton.clone());
        }
    });
    let skeletons = [smallest.unwrap(), largest.unwrap()];
    println!("{} and {} bones", skeletons[0].bones().len(), skeletons[1].bones().len());

    let (mut animations, mut mapped) = (0, 0);
    let mut layers = [0; 3];
    each_animation(havok, |path, ours, theirs| {
        animations += 1;
        layers[ours.layer() as usize] += 1;
        let is_mapped = ours.bones().iter().enumerate().any(|(track, &bone)| bone != Some(track));
        if is_mapped {
            mapped += 1;
        } else if animations % STEP != 0 {
            return;
        }
        let time = ours.duration() / 3.0;
        // Only where they belong is of interest here, so both start from the same tracks.
        let tracks = ours.tracks(time);
        for skeleton in &skeletons {
            let pose = ours.pose(time, skeleton).bones;
            let placed = havok.bones_of_tracks(&tracks, theirs.bones(), skeleton.bones().len());
            let rest = match ours.layer() {
                Layer::Replaces => skeleton.rest_pose(),
                Layer::AddsToBone | Layer::AddsToParent => Pose { bones: vec![Placement::IDENTITY; pose.len()] },
            };
            let expected: Vec<_> =
                placed.into_iter().zip(rest.bones).map(|(placed, rest)| placed.unwrap_or(rest)).collect();
            assert_eq!(pose, expected, "{path}");
        }
    });
    assert_eq!(mapped, 195);
    // As the files say: 941 add in the space of the bone, and 108 in that of its parent.
    assert_eq!(layers, [15_098, 941, 108]);
}

/// The few animations that change numbers beside the bones.
#[test]
#[ignore = "needs the game's executable and files"]
fn tracks_change_the_same_numbers() {
    let game = game();
    let havok = game.havok();
    let mut with_slots = vec![];
    skeletons(havok, |_, skeleton, _| {
        if !skeleton.slots.is_empty() {
            with_slots.push(skeleton.clone());
        }
    });
    assert_eq!(with_slots.len(), 2);
    // One without any, and one with a number that no track changes.
    with_slots[0].slots.clear();
    let other = Slot { name: Name::new("other"), rest: 7.0 };
    with_slots[1].slots.push(other);

    let mut animations = 0;
    each_animation(havok, |path, ours, theirs| {
        let time = ours.duration() / 3.0;
        let tracks = ours.numbers(time);
        if tracks.is_empty() {
            return;
        }
        animations += 1;
        for skeleton in &with_slots {
            let rest: Vec<_> = skeleton.slots.iter().map(|slot| slot.rest).collect();
            assert_eq!(ours.slots(time, skeleton), theirs.slots(&tracks, &rest), "{path}");
        }
    });
    assert_eq!(animations, 4);
}

#[test]
#[ignore = "needs the game's executable"]
fn poses_are_mixed_the_same_way() {
    const BONES: usize = 20;
    let game = game();
    let havok = game.havok();
    let mut random = Random::new(7);
    for round in 0..5_000 {
        let [one, mut other] = [(); 2].map(|()| any_pose(&mut random, BONES));
        // Half of the files have the other sign for the same rotation.
        other.bones[0].rotation = -one.bones[0].rotation;
        let weight = [0.0, 1.0, 0.5, random.unit()][round % 4];
        let weights: Vec<_> = (0..BONES).map(|_| random.unit()).collect();
        let mixed = |change: &dyn Fn(&mut Pose)| {
            let mut pose = one.clone();
            change(&mut pose);
            pose.bones
        };
        let what = || format!("{one:?} and {other:?} by {weight}");

        let ours = mixed(&|pose| pose.apply(&other, Layer::Replaces, weight));
        assert_near(&ours, &havok.blend(&one.bones, &other.bones, weight), &MIXED, what);
        let ours = mixed(&|pose| pose.apply_to_bones(&other, Layer::Replaces, &weights));
        assert_near(&ours, &havok.blend_bones(&one.bones, &other.bones, &weights), &MIXED, what);
        for layer in [Layer::AddsToBone, Layer::AddsToParent] {
            let ours = mixed(&|pose| pose.apply(&other, layer, weight));
            assert_near(&ours, &havok.add(&one.bones, &other.bones, layer, weight), &MIXED, what);
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn scenes_get_the_same_transforms() {
    let game = game();
    let mut random = Random::new(8);
    for _ in 0..200 {
        let mut pose = any_pose(&mut random, 50);
        for bone in &mut pose.bones {
            // As between two keys, where rotations are not as long as 1.
            bone.rotation *= random.between(0.9, 1.1);
        }
        let theirs = game.havok().in_scene(&pose.bones);
        for (ours, theirs) in pose.transforms().zip(theirs) {
            let Transform { rotation, translation, scale } = theirs;
            assert!(ours.rotation.abs_diff_eq(rotation, ROUNDING), "{ours:?}, not {theirs:?}");
            assert_eq!((ours.translation, ours.scale), (translation, scale));
        }
    }
}

/// Changes single bytes of animations. Nothing may panic, whatever they mean then.
#[test]
#[ignore = "needs the game's files"]
fn broken_animations_never_panic() {
    /// One file of this many.
    const STEP: usize = 100;
    let mut random = Random::new(9);
    let (mut files, mut refused, mut accepted) = (0, 0, 0);
    each_file(&["hkaAnimationBinding"], |_, data| {
        files += 1;
        if files % STEP != 0 {
            return;
        }
        let mut data = data.to_vec();
        for _ in 0..50 {
            let place = random.below(u32::try_from(data.len()).unwrap()) as usize;
            let before = std::mem::replace(&mut data[place], random.number() as u8);
            match Packfile::read(&data).and_then(|file| Contents::read(&file)) {
                Ok(contents) => {
                    accepted += 1;
                    for animation in &contents.animations {
                        for time in times(&mut random, animation.duration()).into_iter().chain([f32::NAN, f32::MAX]) {
                            animation.tracks(time);
                            animation.numbers(time);
                            animation.motion().map(|motion| motion.between(time, 0.5, 1, Cut::default()));
                        }
                    }
                }
                Err(_) => refused += 1,
            }
            data[place] = before;
        }
    });
    println!("{refused} refused, {accepted} sampled");
    assert!(refused > 100 && accepted > 100);
}

/// Measures how long a pose takes. Only numbers of a release build mean anything.
#[test]
#[ignore = "needs the game's executable and files, and only measures"]
fn time_of_a_pose() {
    let game = game();
    let mut random = Random::new(10);
    let (mut poses, mut placements) = (0_u32, 0);
    let (mut reading, mut ours_took, mut theirs_took) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
    each_file(&["hkaAnimationBinding"], |_, data| {
        let file = Packfile::read(data).unwrap();
        let start = Instant::now();
        let contents = Contents::read(&file).unwrap();
        reading += start.elapsed();
        let animation = &contents.animations[0];
        let original = game.havok().load_animations(data).animations()[0];
        for time in times(&mut random, animation.duration()) {
            poses += 1;
            let start = Instant::now();
            placements += hint::black_box(animation.tracks(time)).len();
            ours_took += start.elapsed();
            let start = Instant::now();
            hint::black_box(original.tracks(time));
            theirs_took += start.elapsed();
        }
    });
    println!(
        "{poses} poses with {placements} placements: {:?} each, {:?} in the game; {:?} to read an animation",
        ours_took / poses,
        theirs_took / poses,
        reading / 16_147
    );
}
