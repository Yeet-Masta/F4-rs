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
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

use f4_animation::{
    Animation, Contents, Cut, Layer, Placement, Pose, Skeleton,
    animation::packed::Packing,
};
use f4_core::{maths::Transform, random::Random};
use f4_formats::{archive::Archive, hkx::Packfile, nif::{Block, Nif}};
use f4_oracle::{
    data::{archives, each, path_of},
    game::{Game, game},
    havok::{GameAnimation, Havok},
};
use glam::{Mat3, Quat, Vec3};

/// The largest part of a number by which the processor's estimate of a root is off.
const ROOT_ESTIMATE: f32 = 1.5 / 4096.0;
/// The same for a time in frames, after the original has improved the estimate.
const TIME_ESTIMATE: f32 = 4.0 / (1 << 23) as f32;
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

/// By how much each part may differ, for each unit that its group is large.
type Tolerance = [f32; 10];

/// What rounding does.
const ROUNDED: Tolerance = [ROUNDING; 10];

/// Checks that every part of `theirs` is between the smallest and the largest of `ours`, or as near as it says.
fn is_between(ours: &[&Placement], theirs: &Placement, tolerance: &Tolerance) -> bool {
    let size = ours.iter().map(|place| place.translation.length()).fold(1.0, f32::max);
    let limits = ours.iter().map(|place| parts(place));
    let low = limits.clone().reduce(|a, b| std::array::from_fn(|part| a[part].min(b[part]))).unwrap();
    let high = limits.reduce(|a, b| std::array::from_fn(|part| a[part].max(b[part]))).unwrap();
    parts(theirs).iter().enumerate().all(|(part, &value)| {
        let off = tolerance[part] * if part < 3 { size } else { 1.0 };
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
