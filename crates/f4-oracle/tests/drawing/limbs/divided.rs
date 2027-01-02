//! What becomes of each triangle of a limb that is cut.

use std::{
    sync::atomic::{AtomicUsize, Ordering},
};

use f4_core::{maths::Transform, name::Name};
use f4_formats::{
    nif::shape::{VertexLayout, VertexPart},
    shader::read_shaders,
};
use f4_render::limb_cut::{Blade, Cutter, Pieces, Side, Source};
use glam::Vec3;
use half::f16;

use super::{
    super::{processor, shaders},
    Shape, each_worn,
};

/// How far a place can be off that the shader computes and keeps with 16 bits for each number: these have 11 digits.
fn step(triangle: Triangle) -> f32 {
    const STEPS: f32 = 1024.0;
    triangle.into_iter().map(|place| place.abs().max_element()).fold(0.0, f32::max) / STEPS
}

/// A triangle by the places of its corners.
type Triangle = [Vec3; 3];

/// The places of all corners.
fn places(layout: VertexLayout, corners: &[u8]) -> Vec<Vec3> {
    let start = layout.offset(VertexPart::Position).unwrap();
    let place = |corner: &[u8]| {
        let (numbers, _) = corner[start..].as_chunks();
        Vec3::from(numbers.first_chunk::<3>().unwrap().map(|number| f16::from_le_bytes(number).to_f32()))
    };
    corners.chunks_exact(layout.size()).map(place).collect()
}

fn area([a, b, c]: Triangle) -> f32 {
    (b - a).cross(c - a).length() / 2.0
}

fn edges([a, b, c]: Triangle) -> f32 {
    a.distance(b) + b.distance(c) + c.distance(a)
}

/// How much of a triangle is on the side of the body, worked out from how far its corners are from the plane.
fn area_on_body(triangle: Triangle, distances: [f32; 3]) -> f32 {
    let whole = area(triangle);
    // The corner that is alone on its side cuts off a part that is smaller in both directions.
    let alone = |corner: usize| {
        let others = [(corner + 1) % 3, (corner + 2) % 3];
        let part = |other: usize| distances[corner] / (distances[corner] - distances[other]);
        whole * part(others[0]) * part(others[1])
    };
    let on_body: Vec<_> = (0..3).filter(|&corner| distances[corner] > 0.0).collect();
    match on_body[..] {
        [] => 0.0,
        [corner] => alone(corner),
        [_, _] => whole - alone((0..3).find(|corner| !on_body.contains(corner)).unwrap()),
        _ => whole,
    }
}

/// Checks that each triangle of the parts is in exactly one piece, or divided at the plane.
fn check(shape: &Shape<'_>, parts: &[(std::ops::Range<usize>, Side)], blade: &Blade, pieces: &Pieces) -> Result<usize, String> {
    let layout = shape.triangles.geometry.layout;
    let all = places(layout, &shape.triangles.vertices);
    let new = places(pieces.layout, &pieces.corners);
    let distance = |place: Vec3| (place - blade.place).dot(blade.to_body);
    let (mut body, mut limb) = (pieces.body.iter().peekable(), pieces.limb.iter().peekable());
    let (mut whole, mut on_body, mut room, mut divided) = (0.0, 0.0, 0.0, 0);
    let mut bounds = [Vec3::MAX, Vec3::MIN];
    for (range, side) in parts {
        for triangle in &shape.triangles.triangles[range.clone()] {
            let corners = triangle.map(|corner| all[usize::from(corner)]);
            let distances = corners.map(distance);
            let (least, most) = (distances.into_iter().fold(f32::MAX, f32::min), distances.into_iter().fold(f32::MIN, f32::max));
            let step = step(corners);
            // The two lists have the triangles in the same order as the shape.
            let is_right = if body.next_if_eq(&triangle).is_some() {
                match side {
                    Side::Divided => least > -step,
                    Side::Sorted => most > -step,
                    Side::Body => true,
                    Side::Limb => false,
                }
            } else if limb.next_if_eq(&triangle).is_some() {
                match side {
                    Side::Divided | Side::Sorted => most < step,
                    Side::Body => false,
                    Side::Limb => true,
                }
            } else {
                whole += area(corners);
                on_body += area_on_body(corners, distances);
                room += edges(corners) * step;
                divided += 1;
                for corner in corners {
                    let turned = blade.bone * corner;
                    bounds = [bounds[0].min(turned), bounds[1].max(turned)];
                }
                *side == Side::Divided && least < step && most > -step
            };
            if !is_right {
                return Err(format!("{side:?} {triangle:?} with {distances:?} is in the wrong piece"));
            }
        }
    }
    if let Some(left) = body.next().or(limb.next()) {
        return Err(format!("{left:?} is there once more"));
    }
    if pieces.body_end != pieces.limb_end {
        return Err("both ends have other triangles".to_owned());
    }
    let (mut new_whole, mut new_on_body) = (0.0, 0.0);
    for triangle in &pieces.body_end {
        let corners = triangle.map(|corner| new[usize::from(corner)]);
        let distances = corners.map(distance);
        let middle = distances.iter().sum::<f32>();
        // Each is completely on one side.
        if distances.iter().any(|distance| distance * middle.signum() < -step(corners)) {
            return Err(format!("{triangle:?} with {distances:?} is on both sides"));
        }
        new_whole += area(corners);
        new_on_body += if middle > 0.0 { area(corners) } else { 0.0 };
    }
    for (what, new, old) in [("all", new_whole, whole), ("the body", new_on_body, on_body)] {
        if (new - old).abs() > room {
            return Err(format!("{divided} triangles have an area of {new} for {what} instead of {old}, +-{room}"));
        }
    }
    match &pieces.section {
        None if divided == 0 => {}
        Some(section) if divided > 0 => {
            let size = bounds[1] - bounds[0];
            let center = blade.bone.transpose() * (bounds[0] + size / 2.0);
            let width = (size.y + size.z) / 2.0;
            if !section.center.abs_diff_eq(center, 1e-3) || (section.width - width).abs() > 1e-3 {
                return Err(format!("{section:?} instead of {center} and {width}"));
            }
        }
        other => return Err(format!("{other:?} for {divided} triangles")),
    }
    Ok(divided)
}

/// Each of the owner's bodies, clothes and pieces of armor is cut at each bone, at all places that the segment allows,
/// also for other bones, and at one that can be anywhere.
#[test]
#[ignore = "needs the game's files and llvmpipe"]
fn each_triangle_is_in_one_piece_or_divided() {
    let (device, queue) = processor();
    let package = shaders();
    let cutter = Cutter::new(&device, &queue, &read_shaders(&package).unwrap()).unwrap();
    let (cuts, divided) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each_worn(|worn| {
        let mut random = worn.random();
        for shape in worn.shapes() {
            for (segment, bone, number) in all_cuts(&shape) {
                let mut offsets: Vec<f32> = (0..shape.shown.slots(segment).len())
                    .flat_map(|part| shape.shown.cuts(segment, part))
                    .copied()
                    .filter(|&offset| offset != f32::MAX)
                    .collect();
                offsets.push(random.between(0.0, 30.0));
                for offset in offsets {
                    let place = shape.place_of(number);
                    let blade = at(&place, offset);
                    let parts = shape.parts(segment, bone);
                    let pieces = cutter.cut(&source(&shape), &parts, &blade).map_err(|error| error.to_string())?;
                    let count = check(&shape, &parts, &blade, &pieces)
                        .map_err(|error| format!("{segment} at {bone}, {offset}: {error}"))?;
                    cuts.fetch_add(1, Ordering::Relaxed);
                    divided.fetch_add(count, Ordering::Relaxed);
                }
            }
        }
        Ok(())
    });
    let (cuts, divided) = (cuts.into_inner(), divided.into_inner());
    println!("{cuts} cuts divided {divided} triangles");
    assert!(cuts > 5000 && divided > 100_000, "only {cuts} cuts divided {divided} triangles");
}

/// The segments with the bones where they can be cut, and the numbers of these in the skin.
fn all_cuts(shape: &Shape<'_>) -> Vec<(usize, Name, usize)> {
    let of_segment = |segment| shape.cuttable(segment).into_iter().map(move |(bone, number)| (segment, bone, number));
    (0..shape.shown.len()).flat_map(of_segment).collect()
}

/// A cut this far along a bone.
fn at(bone: &Transform, offset: f32) -> Blade {
    Blade {
        place: bone.point(Vec3::X * offset.max(0.0)),
        to_body: bone.rotation * Vec3::NEG_X,
        bone: bone.rotation,
    }
}

fn source<'a>(shape: &Shape<'a>) -> Source<'a> {
    let triangles = shape.triangles;
    Source { layout: triangles.geometry.layout, corners: &triangles.vertices, triangles: &triangles.triangles }
}
