//! Poses that are mapped, mirrored and moved bone by bone, compared with the game's own Havok.
//!
//! # How near the two have to be
//!
//! As for animations, the same bits are not possible: the original starts divisions and roots from an estimate of the
//! processor, and has its own formulas for angles. Beyond rounding, one thing makes a difference: an angle from a cosine
//! near 1 or -1 can only be known to about a thousandth, by either of them. [`doubt`] says how large that is for a limb,
//! and [`eye_doubt`] for a look.

mod original;

use std::cell::{Cell, RefCell};

use f4_animation::{
    Contents, Distances, Mapping, Mirror, Mirrored, MovingPose, Placement, Pose, Skeleton,
    feet::{Foot, Ground, Leg, Speed, Step},
    reach::{Children, Gaze, Goal, Limb, Range, Strength},
};
use f4_core::random::Random;
use f4_formats::hkx::{Object, Packfile, Value};
use f4_oracle::{
    data::{archives, path_of},
    game::{Game, game},
};
use glam::{Quat, Vec3};
use original::{Conversion, File, GameSkeleton, look_at, usual_speed};

/// How much numbers around 1 may differ from rounding alone.
const ROUNDING: f32 = 3e-6;

/// Calls `check` with every Havok file of the game and its add-ons that can have skeletons.
fn each_file(mut check: impl FnMut(&str, &[u8])) {
    for (path, archive) in &archives() {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if !(name.starts_with("Fallout4 - ") || name.starts_with("DLC")) {
            continue;
        }
        for entry in archive.entries() {
            let path = path_of(entry).to_ascii_lowercase();
            if path.ends_with(".hkx") && path.contains("skeleton") {
                check(&path, &archive.read(entry).unwrap());
            }
        }
    }
}

/// Both versions of each skeleton.
fn each_skeleton(game: &Game, mut check: impl FnMut(&str, &Skeleton, &GameSkeleton)) {
    each_file(|path, data| {
        let ours = Contents::read(&Packfile::read(data).unwrap()).unwrap().skeletons;
        let theirs = File::load(game, data).skeletons;
        assert_eq!(ours.len(), theirs.len(), "{path}");
        for (ours, theirs) in ours.iter().zip(&theirs) {
            check(path, ours, theirs);
        }
    });
}

/// The objects of one class that the root of a file names, in its order.
fn named<'a>(file: &'a Packfile, class: &str) -> Vec<Object<'a>> {
    let variants = file.root().get("namedVariants").unwrap().as_list().unwrap();
    let variants = variants.iter().filter_map(|named| match named.as_object().unwrap().get("variant") {
        Some(Value::Link(object)) => object,
        _ => None,
    });
    variants.filter(|object| object.class_name() == class).collect()
}

/// Checks that two poses are as near to each other as `tolerance`, for numbers around 1.
fn assert_near(ours: &[Placement], theirs: &[Placement], tolerance: f32, what: impl Fn() -> String) {
    assert_eq!(ours.len(), theirs.len(), "{}", what());
    let size = ours.iter().map(|place| place.translation.length()).fold(1.0, f32::max);
    for (bone, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
        let scale = tolerance * ours.scale.max_element().max(1.0);
        let is_near = ours.translation.abs_diff_eq(theirs.translation, tolerance * size)
            && ours.rotation.abs_diff_eq(theirs.rotation, tolerance)
            && ours.scale.abs_diff_eq(theirs.scale, scale);
        assert!(is_near, "{}, {bone}, within {tolerance} of {size}: {ours:?}, not {theirs:?}", what());
    }
}

fn below(random: &mut Random, count: usize) -> usize {
    random.below(u32::try_from(count).unwrap()) as usize
}

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

fn any_direction(random: &mut Random) -> Vec3 {
    (any_vector(random) + Vec3::splat(1e-3)).normalize()
}

fn any_rotation(random: &mut Random) -> Quat {
    Quat::from_scaled_axis(any_vector(random) * 3.0)
}

fn any_place(random: &mut Random) -> Placement {
    Placement {
        translation: any_vector(random) * 50.0,
        rotation: any_rotation(random),
        scale: any_vector(random) * 0.5 + Vec3::ONE,
    }
}

fn any_pose(random: &mut Random, skeleton: &Skeleton) -> Pose {
    Pose { bones: skeleton.bones().iter().map(|_| any_place(random)).collect() }
}

/// The skeleton at rest, but each bone is turned.
fn bent(random: &mut Random, skeleton: &Skeleton) -> Pose {
    let mut pose = skeleton.rest_pose();
    for bone in &mut pose.bones {
        bone.rotation = (bone.rotation * Quat::from_scaled_axis(any_vector(random))).normalize();
    }
    pose
}

/// Every mapping between two skeletons, from actors to ragdolls and back.
#[test]
#[ignore = "needs the game's executable and files"]
fn every_mapping_gives_the_same_poses() {
    let game = game();
    let mut random = Random::new(1);
    let (mut mappings, mut bones) = (0, 0);
    each_file(|path, data| {
        let file = Packfile::read(data).unwrap();
        let objects = named(&file, "hkaSkeletonMapper");
        let theirs = File::load(&game, data).mappings;
        assert_eq!(objects.len(), theirs.len(), "{path}");
        for (object, theirs) in objects.into_iter().zip(theirs) {
            mappings += 1;
            let ours = Mapping::read(object).unwrap();
            for round in 0..20 {
                let (pose, local) = match round {
                    0 => (ours.from.rest_pose(), ours.to.rest_pose()),
                    1..10 => (bent(&mut random, &ours.from), bent(&mut random, &ours.to)),
                    _ => (any_pose(&mut random, &ours.from), any_pose(&mut random, &ours.to)),
                };
                let pose = pose.in_model(&ours.from);
                for distances in [Distances::Free, Distances::OfRest, Distances::OfPose] {
                    let mapped = ours.pose(&pose, &local, distances).bones;
                    bones += mapped.len();
                    // Chains are turned by rotations that come from two roots.
                    let theirs = theirs.pose(&pose.bones, &local.bones, distances);
                    assert_near(&mapped, &theirs, 10.0 * ROUNDING, || format!("{path} {round} {distances:?}"));
                }
            }
        }
    });
    println!("{mappings} mappings, {bones} placements");
    // The base game has 62 of them, and the add-ons the others.
    assert_eq!(mappings, 86);
}

/// Bones are moved and asked for in any order.
#[test]
#[ignore = "needs the game's executable and files"]
fn moved_bones_are_at_the_same_places() {
    let game = game();
    let mut random = Random::new(2);
    each_skeleton(&game, |path, skeleton, game_skeleton| {
        for round in 0..6 {
            let pose = any_pose(&mut random, skeleton);
            let is_model = round % 2 == 1;
            let mut ours =
                if is_model { MovingPose::from_model(skeleton, &pose) } else { MovingPose::new(skeleton, &pose) };
            let mut theirs = game_skeleton.moving(&pose.bones, is_model);
            for step in 0..30 {
                let bone = below(&mut random, skeleton.bones().len());
                let place = any_place(&mut random);
                let what = || format!("{path} {round} {step}");
                let children = if random.below(2) == 0 { Children::Follow } else { Children::Stay };
                match random.below(4) {
                    0 => assert_near(&[ours.in_parent(bone)], &[theirs.in_parent(bone)], ROUNDING, what),
                    1 => assert_near(&[ours.in_model(bone)], &[theirs.in_model(bone)], ROUNDING, what),
                    2 => {
                        ours.set_in_parent(bone, place);
                        theirs.set_in_parent(bone, place);
                    }
                    _ => {
                        ours.set_in_model(bone, place, children);
                        theirs.set_in_model(bone, place, children);
                    }
                }
            }
            let what = || format!("{path} {round} at the end");
            assert_near(&ours.clone().into_pose().bones, &theirs.pose(), ROUNDING, what);
            assert_near(&ours.into_model().bones, &theirs.model(), ROUNDING, what);
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn poses_are_the_same_in_the_world() {
    let game = game();
    let mut random = Random::new(3);
    each_skeleton(&game, |path, skeleton, game_skeleton| {
        let pose = any_pose(&mut random, skeleton);
        let world = any_place(&mut random);
        let model = pose.at(&world.inverse());
        for (conversion, ours) in [
            (Conversion::ModelToWorld, pose.at(&world)),
            (Conversion::WorldToModel, model.clone()),
            (Conversion::ParentsToWorld, pose.in_model(skeleton).at(&world)),
            (Conversion::WorldToParents, MovingPose::from_model(skeleton, &model).into_pose()),
        ] {
            let theirs = game_skeleton.convert(conversion, &pose.bones, &world);
            assert_near(&ours.bones, &theirs, ROUNDING, || format!("{path} {conversion:?}"));
        }

        let bone = below(&mut random, skeleton.bones().len());
        let (theirs, size) = game_skeleton.bone_in_model(&pose.bones, bone);
        let ours = MovingPose::new(skeleton, &pose).in_model(bone);
        assert_near(&[ours], &[Placement { scale: size, ..theirs }], ROUNDING, || format!("{path} {bone} alone"));
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn bones_have_the_same_families() {
    let game = game();
    let mut random = Random::new(4);
    let mut chains = 0;
    each_skeleton(&game, |path, ours, theirs| {
        for _ in 0..20 {
            let [bone, other] = [(); 2].map(|()| below(&mut random, ours.bones().len()));
            let ancestors: Vec<_> = ours.ancestors(bone).collect();
            assert_eq!(ours.descendants(bone), theirs.descendants(bone), "{path} {bone}");
            assert_eq!(ancestors, theirs.ancestors(bone), "{path} {bone}");
            for start in [other, bone].into_iter().chain(ancestors) {
                let chain = ours.chain(start, bone);
                chains += usize::from(chain.is_some());
                assert_eq!(chain, theirs.chain(start, bone), "{path} {start} {bone}");
            }
        }
    });
    assert!(chains > 10_000, "{chains}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn mirrored_poses_are_the_same() {
    let game = game();
    let mut random = Random::new(5);
    each_skeleton(&game, |path, skeleton, game_skeleton| {
        for round in 0..4 {
            let bones = skeleton.bones().len();
            // Characters of the game have a list with all bones, or an empty one. All mirror along x.
            let partners: Vec<_> = (0..if round == 0 { 0 } else { bones }).map(|_| below(&mut random, bones)).collect();
            let axis = if round < 2 { Vec3::X } else { any_direction(&mut random) };
            let axis = Quat::from_vec4(axis.extend(0.0));
            let (ours, theirs) = (Mirror::new(skeleton, &partners, axis), game_skeleton.mirror(&partners, axis));
            let pose = any_pose(&mut random, skeleton);
            for kind in [Mirrored::Places, Mirrored::Additions] {
                let mut expected = pose.bones.clone();
                for (bone, place) in pose.bones.iter().enumerate() {
                    let partner = partners.get(bone).copied().unwrap_or(bone);
                    assert_eq!(ours.partner(bone), Some(partner));
                    expected[partner] = theirs.place(place, partner, kind == Mirrored::Additions);
                }
                assert_near(&ours.pose(&pose, kind).bones, &expected, ROUNDING, || format!("{path} {round} {kind:?}"));
            }
            let [motion, expected] = [ours.motion(&pose.bones[0]), theirs.motion(&pose.bones[0])];
            assert_near(&[motion], &[expected], ROUNDING, || format!("{path} {round}, motion"));
        }
    });
}

/// The path that another one leads to if it goes up with `..`. Characters have the names of files from before these were
/// converted, which ended with `.hkt`.
fn resolved(path: &str) -> String {
    let mut folders = vec![];
    for part in path.split('\\') {
        if part == ".." {
            folders.pop();
        } else {
            folders.push(part);
        }
    }
    folders.join(r"\").to_ascii_lowercase().replace(".hkt", ".hkx")
}

/// The mirrors that characters of the game have: as the game reads them, with the skeletons that they name.
#[test]
#[ignore = "needs the game's files"]
fn mirrors_of_all_characters_can_be_read() {
    /// An object of a class in a file.
    fn find<'a>(file: &'a Packfile, class: &str) -> Option<Object<'a>> {
        file.objects().find(|object| object.class_name() == class)
    }

    let archives = archives();
    let (mut mirrors, mut partners) = (0, 0);
    for (path, archive) in &archives {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if !(name.starts_with("Fallout4 - ") || name.starts_with("DLC")) {
            continue;
        }
        for entry in archive.entries() {
            let path = path_of(entry).to_ascii_lowercase();
            let Some((project, _)) = path.split_once(r"\characters\").filter(|_| path.ends_with(".hkx")) else {
                continue;
            };
            let data = archive.read(entry).unwrap();
            let file = Packfile::read(&data).unwrap();
            let Some(info) = find(&file, "hkbMirroredSkeletonInfo") else { continue };
            let texts = find(&file, "hkbCharacterStringData").unwrap();
            let Some(Value::Text(Some(rig))) = texts.get("rigName") else { continue };
            let rig = resolved(&format!(r"{project}\{rig}"));
            let Some(rig) = archives.iter().find_map(|(_, archive)| Some(archive.read(archive.find(&rig)?).unwrap()))
            else {
                continue;
            };
            let skeletons = Contents::read(&Packfile::read(&rig).unwrap()).unwrap().skeletons;
            let mirror = Mirror::read(info, &skeletons[0]).unwrap_or_else(|error| panic!("{path}: {error}"));
            mirrors += 1;
            partners += (0..skeletons[0].bones().len()).filter(|&bone| mirror.partner(bone) != Some(bone)).count();
        }
    }
    println!("{mirrors} mirrors, {partners} bones with a partner");
    assert!(mirrors > 300 && partners > 1_000, "{mirrors} mirrors, {partners} bones with a partner");
}

/// A limb somewhere in a skeleton, whose bones are not at the same place. They may have others between them.
fn any_limb(random: &mut Random, skeleton: &Skeleton) -> Option<Limb> {
    let rest = skeleton.rest_pose().in_model(skeleton).bones;
    (0..20).find_map(|_| {
        let end = below(random, skeleton.bones().len());
        let above: Vec<_> = skeleton.ancestors(end).collect();
        let lower = below(random, above.len().checked_sub(1).filter(|&count| count > 0)?);
        let upper = lower + 1 + below(random, above.len() - lower - 1);
        let hinge = any_direction(random);
        let limb = Limb::new(above[upper], above[lower], end, hinge);
        let length = |one: usize, other: usize| rest[one].translation.distance(rest[other].translation);
        let is_long = length(limb.upper, limb.lower) > 0.1 && length(limb.lower, limb.end) > 0.1;
        is_long.then_some(limb)
    })
}

/// How far off a limb may be in any direction, if each number that it follows from is off by a few units in the last
/// place. `target` is where the end, or the point `tip` of it, is to be.
fn doubt(limb: &Limb, model: &[Placement], after: &[Placement], target: Vec3, tip: Vec3) -> f32 {
    /// How many units in the last place add up.
    const UNITS: f32 = 8.0;

    let hinge = (model[limb.lower].rotation * limb.hinge).normalize();
    let upper = (model[limb.lower].translation - model[limb.upper].translation).reject_from(hinge);
    let fore = (model[limb.end].point(tip) - model[limb.lower].translation).reject_from(hinge);
    let distance = target.distance(model[limb.upper].translation);
    let reached = after[limb.end].point(tip).distance(after[limb.upper].translation);

    let size = after.iter().map(|bone| bone.translation.length()).fold(1.0, f32::max);
    let error = UNITS * f32::EPSILON * size / upper.length().min(fore.length());
    // An angle from a cosine is less certain the nearer that is to 1 or -1.
    let of_angle = |cosine: f32, error: f32| error / (1.0 - cosine * cosine).max(0.0).sqrt().max(error.sqrt());
    let current = (-upper).normalize().dot(fore.normalize());
    let product = 2.0 * upper.length() * fore.length();
    let sides = upper.length_squared() + fore.length_squared();
    let wanted = ((sides - distance * distance) / product).clamp(-1.0, 1.0);
    of_angle(wanted, error * (sides + distance * distance) / product)
        + of_angle(current, error)
        + error * size / reached.min(distance)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn limbs_reach_the_same_places() {
    let game = game();
    let mut random = Random::new(6);
    let (mut limbs, mut close) = (0, 0);
    each_skeleton(&game, |path, skeleton, game_skeleton| {
        for round in 0..40 {
            let Some(mut limb) = any_limb(&mut random, skeleton) else { continue };
            if random.below(2) == 0 {
                limb.min_angle = random.between(0.0, 1.5);
                limb.max_angle = random.between(1.5, 3.1);
            }
            if random.below(3) == 0 {
                limb.max_bend = Some(random.between(0.01, 1.0));
            }
            if random.below(2) == 0 {
                limb.grip = Placement {
                    translation: any_vector(&mut random) * 5.0,
                    rotation: any_rotation(&mut random),
                    ..Placement::IDENTITY
                };
            }
            // Bones that hang from the limb, but not those that lead to its end.
            let mut twist = |bone: usize| {
                let mut beside = skeleton.descendants(bone);
                beside.retain(|&bone| bone != limb.end && skeleton.ancestors(limb.end).all(|other| other != bone));
                (!beside.is_empty() && random.below(2) == 0).then(|| beside[below(&mut random, beside.len())])
            };
            (limb.upper_twist, limb.lower_twist) = (twist(limb.upper), twist(limb.lower));

            let pose = bent(&mut random, skeleton);
            let model = pose.in_model(skeleton).bones;
            let [upper, lower, end] = [limb.upper, limb.lower, limb.end].map(|bone| model[bone].translation);
            let length = upper.distance(lower) + lower.distance(end);
            let place = upper + any_direction(&mut random) * length * random.between(0.05, 1.3);
            let mut goal = Goal {
                place: (random.below(4) > 0).then_some(place),
                rotation: (random.below(2) == 0).then(|| any_rotation(&mut random)),
            };
            let is_opposite = round % 8 == 0;
            if is_opposite {
                // Exactly the other way, so that no axis follows from the two directions.
                limb.grip = Placement::IDENTITY;
                goal = Goal { place: Some(upper * 2.0 - end), rotation: None };
            }
            let place = goal.place.unwrap_or(place);
            let strength = if random.below(2) == 0 {
                Strength::of(1.0)
            } else {
                Strength { upper: random.unit(), lower: random.unit(), end: random.unit() }
            };

            let mut ours = MovingPose::new(skeleton, &pose);
            let mut theirs = game_skeleton.moving(&pose.bones, false);
            limb.reach(&goal, strength, &mut ours);
            theirs.reach(&limb, &goal, strength);
            let ours = ours.into_model().bones;
            let (target, tip) = goal.rotation.map_or((place, limb.grip.translation), |rotation| {
                (place - rotation * limb.grip.rotation.conjugate() * limb.grip.translation, Vec3::ZERO)
            });
            let doubt = goal.place.map_or(0.0, |_| doubt(&limb, &model, &ours, target, tip));
            // The axis of half a turn is made of two of the three coordinates, which can be small.
            let doubt = if is_opposite { 10.0 * doubt } else { doubt };
            limbs += 1;
            let theirs = theirs.model();
            let size = ours.iter().map(|bone| bone.translation.length()).fold(1.0, f32::max);
            close += usize::from(ours.iter().zip(&theirs).all(|(ours, theirs)| {
                ours.translation.abs_diff_eq(theirs.translation, 1e-4 * size)
                    && ours.rotation.abs_diff_eq(theirs.rotation, 1e-4)
            }));
            let what = || format!("{path} {round} {limb:?} {goal:?} {strength:?}");
            assert_near(&ours, &theirs, ROUNDING + doubt, what);
        }
    });
    println!("{limbs} limbs, {close} of them within a ten-thousandth");
    assert!(limbs > 5_000 && close > limbs * 9 / 10, "{limbs} limbs, {close} of them within a ten-thousandth");
}

/// How far off the correction for an eye may be that is `beside` the line on which a bone looks.
///
/// The original makes it out of fourth powers of the distance, of which hardly anything is left if the eye is near the
/// line. Ours comes from a single division.
fn eye_doubt(distance: f32, beside: f32) -> f32 {
    const UNITS: f32 = 4.0;
    let part = beside / distance;
    if part == 0.0 { 0.0 } else { (UNITS * f32::EPSILON / part.powi(3)).min(f32::EPSILON.sqrt() / part) }
}

#[test]
#[ignore = "needs the game's executable"]
fn heads_look_at_the_same_places() {
    let game = game();
    game.havok();
    let mut random = Random::new(7);
    let (mut in_range, mut close) = (0, 0);
    for round in 0..200_000 {
        let middle = any_direction(&mut random);
        let range = if round % 2 == 0 {
            Range::Cone(random.between(0.05, 3.0))
        } else {
            Range::Sides {
                upward: middle.cross(any_direction(&mut random)).normalize(),
                left: random.between(0.0, 2.0),
                right: random.between(-2.0, 0.0),
                up: random.between(0.0, 1.5),
                down: random.between(-1.5, 0.0),
            }
        };
        let eye = if round % 3 == 0 { Vec3::ZERO } else { any_vector(&mut random) * 10.0 };
        let gaze = Gaze { forward: any_direction(&mut random), eye, middle, range };
        let bone = Placement { translation: any_vector(&mut random) * 100.0, ..any_place(&mut random) };
        let target = bone.translation + any_direction(&mut random) * random.between(0.5, 300.0);
        let strength = random.unit();

        let ours = gaze.look_at(&bone, target, strength);
        let (theirs, is_in_range) = look_at(&game, &gaze, &bone, target, strength);
        in_range += usize::from(is_in_range);
        close += usize::from(ours.rotation.abs_diff_eq(theirs, 1e-5));
        let doubt = eye_doubt(target.distance(bone.translation), eye.reject_from(gaze.forward).length());
        assert!(
            ours.rotation.abs_diff_eq(theirs, 1e-3 + doubt) && ours.is_in_range == is_in_range,
            "{gaze:?} {bone:?} {target} {strength}, within {doubt}: {ours:?}, not {theirs} {is_in_range}"
        );
    }
    println!("{in_range} in range, {close} within a hundred-thousandth");
    assert!(close > 100_000, "{close} within a hundred-thousandth");
}

#[test]
#[ignore = "needs the game's executable"]
fn feet_have_the_same_speed_at_first() {
    assert_eq!(Speed::default(), usual_speed(&game()));
}

/// A floor of tiles, each with its own height and slope. Some are missing, and many are about as steep as others.
fn floor(start: Vec3, end: Vec3) -> Option<Ground> {
    const TILE: f32 = 15.0;
    let [column, row] = [start.x, start.y].map(|place| (place / TILE).floor() as i32);
    let mut random = Random::new((column * 1000 + row) as u32);
    let height = random.between(-6.0, 6.0);
    let is_alike = random.below(2) == 0;
    let mut slope = || {
        let any = random.signed_unit();
        if is_alike { any.signum() * 0.8 + any * 0.02 } else { any * any.abs() * 2.5 }
    };
    let slopes = [slope(), slope()];
    if random.below(8) == 0 {
        return None;
    }
    let [x, y] = [start.x - column as f32 * TILE, start.y - row as f32 * TILE];
    let ground = height + slopes[0] * x + slopes[1] * y;
    let part = (start.z - ground) / (start.z - end.z);
    let normal = Vec3::new(-slopes[0], -slopes[1], 1.0).normalize();
    (0.0..=1.0).contains(&part).then_some(Ground { part, normal })
}

/// Legs of all kinds walk over an uneven floor.
#[test]
#[ignore = "needs the game's executable and files"]
fn feet_stand_on_the_ground_in_the_same_way() {
    let game = game();
    let mut random = Random::new(8);
    let (mut frames, mut grounded) = (0, 0);
    each_skeleton(&game, |path, skeleton, game_skeleton| {
        let Some(mut limb) = any_limb(&mut random, skeleton) else { return };
        // Without straight legs, angles are known well enough to compare them closely.
        (limb.min_angle, limb.max_angle) = (random.between(0.2, 0.6), random.between(2.2, 2.9));
        let pose = bent(&mut random, skeleton);
        let bones = pose.in_model(skeleton).bones;
        let ankle = bones[limb.end];
        // Short legs on something huge, such as a building, would mostly compare how the large numbers are rounded.
        let [upper, lower] = [limb.upper, limb.lower].map(|bone| bones[bone].translation);
        let shortest = upper.distance(lower).min(lower.distance(ankle.translation));
        if bones.iter().any(|bone| bone.translation.length() > 50.0 * shortest) {
            return;
        }
        let low = ankle.translation.z;
        let leg = Leg {
            limb,
            toe: if random.below(4) == 0 { Vec3::ZERO } else { any_vector(&mut random) * 20.0 },
            up: Vec3::Z,
            model_up: Vec3::Z,
            ground: low - random.between(0.0, 10.0),
            planted_height: low + random.between(-3.0, 3.0),
            raised_height: low + random.between(4.0, 10.0),
            min_height: low - random.between(5.0, 40.0),
            max_height: low + random.between(5.0, 40.0),
            feels_up: random.between(10.0, 50.0),
            feels_down: random.between(10.0, 50.0),
            holds_still: random.below(2) == 0,
        };
        let (mut ours, mut theirs) = (Foot::new(leg), game_skeleton.foot(&leg));
        let mut model = Placement { rotation: Quat::from_rotation_z(random.between(-3.0, 3.0)), ..Placement::IDENTITY };
        model.translation = Vec3::new(random.between(-500.0, 500.0), random.between(-500.0, 500.0), -low);
        for frame in 0..60 {
            frames += 1;
            let lift = any_vector(&mut random) * 8.0;
            model.translation += Vec3::new(random.between(-6.0, 6.0), random.between(-6.0, 6.0), 0.0);
            let step = Step {
                animated_ankle: Placement { translation: ankle.translation + lift, ..ankle },
                model,
                is_on: frame % 20 < 16,
                keeps_toe_up: random.below(2) == 0,
                max_bend: (random.below(3) == 0).then(|| random.between(0.1, 1.0)),
                speed: if frame < 20 {
                    Speed::default()
                } else {
                    Speed {
                        on_off: random.unit(),
                        rising: random.unit(),
                        falling: random.unit(),
                        planted: random.unit(),
                        raised: random.unit(),
                        holding: random.unit(),
                    }
                },
            };
            let what = || format!("{path}, frame {frame}, {leg:?}, {step:?}");

            // At the edge of a tile, rounding could decide which one is hit, so both get the same answers.
            let casts = RefCell::new(vec![]);
            let mut game_pose = game_skeleton.moving(&pose.bones, false);
            let expected = theirs.place(&step, &mut game_pose, &|start, end| {
                let ground = floor(start, end);
                casts.borrow_mut().push((start, end, ground));
                ground
            });
            let (casts, next) = (casts.into_inner(), Cell::new(0));
            let mut own_pose = MovingPose::new(skeleton, &pose);
            let footing = ours.place(&step, &mut own_pose, |start, end| {
                let (game_start, game_end, ground) = casts[next.replace(next.get() + 1)];
                let is_same = start.abs_diff_eq(game_start, 5e-3) && end.abs_diff_eq(game_end, 5e-3);
                assert!(is_same, "{}: {start} to {end}, not {game_start} to {game_end}", what());
                ground
            });
            assert_eq!(next.get(), casts.len(), "{}", what());

            grounded += usize::from(footing.is_grounded);
            let is_same = footing.is_grounded == expected.is_grounded
                && footing.normal.abs_diff_eq(expected.normal, 1e-3)
                && footing.place.abs_diff_eq(expected.place, 5e-3)
                && (footing.too_low - expected.too_low).abs() < 5e-3;
            assert!(is_same, "{}: {footing:?}, not {expected:?}", what());
            assert_near(&own_pose.into_model().bones, &game_pose.model(), 1e-3, what);
        }
    });
    println!("{frames} frames, {grounded} on the ground");
    assert!(grounded > frames / 4 && grounded < frames, "{grounded} of {frames}");
}
