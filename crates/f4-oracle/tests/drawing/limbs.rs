//! Limbs that the game's own shader cuts off.

use std::collections::BTreeMap;

use f4_core::{maths::Transform, name::Name};
use f4_formats::{
    archive::{Archive, Entry},
    body::SegmentBones,
    nif::{Block, Nif, shape::{SegmentedTriShape, VertexLayout, VertexPart}},
    shader::read_shaders,
};
use f4_oracle::data::{archives, path_of};
use f4_render::limb_cut::{Blade, Cutter, Pieces, Side, Source};
use f4_scene::{limbs::{cut, segments::ShownSegments}};
use glam::Vec3;
use half::f16;

use super::{processor, shaders};

fn place(layout: VertexLayout, corners: &[u8], index: u16) -> Vec3 {
    let start = usize::from(index) * layout.size() + layout.offset(VertexPart::Position).unwrap();
    Vec3::from([0, 2, 4].map(|o| f16::from_le_bytes([corners[start + o], corners[start + o + 1]]).to_f32()))
}
fn eye(p: &Pieces, index: u16) -> f32 {
    let start = usize::from(index) * p.layout.size() + p.layout.offset(VertexPart::Eye).unwrap();
    f32::from_le_bytes(p.corners[start..start + 4].try_into().unwrap())
}

#[test]
#[ignore = "explore"]
fn explore() {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let t = std::time::Instant::now();
    let cutter = Cutter::new(&device, &queue, &groups).unwrap();
    println!("cutter {:?}", t.elapsed());
    let archives: Vec<Archive> = archives().into_iter().map(|(_, a)| a).collect();
    let find = |path: &str| archives.iter().flat_map(|a| a.entries().iter().map(move |e| (a, e))).find(|(_, e): &(&Archive, &Entry)| path_of(e).eq_ignore_ascii_case(path)).map(|(a, e)| a.read(e).unwrap());
    let nif = Nif::read(&find(r"meshes\actors\character\characterassets\malebody.nif").unwrap()).unwrap();
    for block in &nif.blocks {
        let Block::BSSubIndexTriShape(shape) = block else { continue };
        let SegmentedTriShape { shape, segments } = &**shape;
        let name = &shape.geometry.placed.object.name;
        println!("{name} {} triangles {} corners file {} layout {:x}", shape.triangles.len(), shape.vertex_count, segments.file, shape.geometry.layout.bits);
        let ssf = find(&segments.file).or_else(|| find(&format!(r"meshes\{}", segments.file))).unwrap();
        let bones: BTreeMap<Box<str>, SegmentBones> = SegmentBones::read(&ssf).unwrap();
        let bones = bones.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, b)| b);
        let shown = ShownSegments::new(segments, shape.triangles.len());
        let of = cut::Shape { segments: &shown, bones };
        let Some(Block::BSSkinInstance(skin)) = nif.get(shape.geometry.skin) else { panic!() };
        let Some(Block::BSSkinBoneData(fitted)) = nif.get(skin.data) else { panic!() };
        for (number, bone) in skin.bones.iter().enumerate() {
            let bone_name: Name = nif.get(*bone).unwrap().placed().unwrap().object.name;
            let bare = Name::new(bone_name.trim_end_matches("_skin"));
            for segment in 0..shown.len() {
                let Some(offset) = of.closest_cut(segment, bare, 5.0) else { continue };
                let back: Transform = fitted.bones[number].transform.inverse();
                let blade = Blade { place: back.point(Vec3::X * offset.max(0.0)), to_body: back.rotation * -Vec3::X, bone: back.rotation };
                let sides = cut::sides(&of, segment, bare);
                let parts: Vec<_> = sides.iter().map(|(r, s)| (r.clone(), match s { cut::Side::Divided => Side::Divided, cut::Side::Sorted => Side::Sorted, cut::Side::Body => Side::Body, cut::Side::Limb => Side::Limb })).collect();
                let t = std::time::Instant::now();
                let p = cutter.cut(&Source { layout: shape.geometry.layout, corners: &shape.vertices, triangles: &shape.triangles }, &parts, &blade).unwrap();
                println!("{segment} {bone_name} at {offset}: {parts:?} {:?}: body {} limb {} ends {} {} cuffs {} {} corners {} {:?}", t.elapsed(), p.body.len(), p.limb.len(), p.body_end.len(), p.limb_end.len(), p.body_cuff.len(), p.limb_cuff.len(), p.corners.len() / p.layout.size(), p.section);
                for (what, list) in [("be", &p.body_end), ("le", &p.limb_end), ("bc", &p.body_cuff)] {
                    for t in list.iter().take(6) {
                        println!("   {what} {t:?} eyes {:?} dist {:?}", t.map(|i| eye(&p, i)), t.map(|i| (place(p.layout, &p.corners, i) - blade.place).dot(blade.to_body)));
                    }
                }
            }
        }
    }
}
