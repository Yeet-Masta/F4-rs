//! Exploration.
use std::{collections::BTreeMap, fs};
use f4_formats::{face::FaceShape, nif::{Nif, Block, shape::VertexPart}, plugin};
use f4_forms::{Forms, FormId, Link, head::HeadPart, person::Person, inheritance::People, load_order::{ADD_ONS, Found, LoadOrder}};
use f4_oracle::data;
use f4_platform::files::{Files, Settings, in_folder};
use f4_scene::head::HeadMaker;
use glam::Vec3;

fn flatten(link: Link<HeadPart>, forms: &Forms, used: &mut u32, out: &mut Vec<FormId>) {
    let Some(p) = forms.get(link) else { return };
    let uniq = matches!(p.data.kind, 1..=4 | 6 | 8 | 9);
    if *used >> p.data.kind & 1 != 0 && uniq { return }
    if !out.contains(&p.id) { out.push(p.id) }
    *used |= 1 << p.data.kind;
    for e in p.data.extra_parts.iter().flatten() { flatten(*e, forms, used, out) }
}
fn positions(s: &f4_formats::nif::shape::TriShape) -> Vec<Vec3> {
    let l = s.geometry.layout; let o = l.offset(VertexPart::Position).unwrap();
    s.vertices.chunks_exact(l.size()).map(|v| {
        if l.has_full_precision() { Vec3::from_array(std::array::from_fn(|i| f32::from_le_bytes(v[o+i*4..o+i*4+4].try_into().unwrap()))) }
        else { Vec3::from_array(std::array::from_fn(|i| half::f16::from_le_bytes(v[o+i*2..o+i*2+2].try_into().unwrap()).to_f32())) }
    }).collect()
}
#[test]
#[ignore = "x"]
fn explore() {
    let mut contents = BTreeMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let d = fs::read(&path).unwrap(); let (header, _) = plugin::read(&d).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), d); Found { name, written, header }
    }).collect();
    let order = LoadOrder::new(found, &[], "").unwrap();
    let mut forms = Forms::default();
    for p in order.plugins() { forms.load(p, &contents[&p.name], None).unwrap(); }
    let mut files = Files::new(data::folder());
    files.add_all(&Settings::default(), &ADD_ONS, &[]).unwrap();
    let people = People::new(&forms);
    let all: Vec<_> = forms.people.iter().filter_map(|p| { let p = people.get(p.id).unwrap();
        let path = format!(r"Meshes\Actors\Character\FaceGenData\FaceGeom\{}\{:08X}.nif", order.plugins()[(p.id.0>>24) as usize].name, p.id.0 & 0xffffff);
        files.exists(&path).then_some((p, path)) }).collect();
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|sc| for t in 0..4 { let (all, out, files, forms) = (&all, &out, &files, &forms); sc.spawn(move || {
        let mut maker = HeadMaker::new(forms, |p| files.read(p).ok());
        for (p, path) in all.iter().skip(t * 2).step_by(8) {
            let nif = Nif::read(&files.read(path).unwrap()).unwrap();
            let pieces = maker.make(&p.data).unwrap();
            for piece in &pieces {
                let name = piece.part.name.unwrap();
                let ours = piece.mesh.blocks.iter().find_map(Block::shape).unwrap();
                let Some(theirs) = nif.blocks.iter().filter_map(Block::shape).find(|s| s.geometry.placed.object.name == name) else { println!("{} no {name}", p.id); continue };
                let (a, b) = (positions(ours), positions(theirs));
                let d: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a.distance(*b)).collect();
                let max = d.iter().copied().fold(0., f32::max); let mean = d.iter().sum::<f32>() / d.len() as f32;
                out.lock().unwrap().push((max, mean, p.id, p.name.unwrap().to_string(), name.to_string(), piece.part.data.kind, a.len() == b.len()));
            }
        }
    }); });
    let mut out = out.into_inner().unwrap(); out.sort_by(|a, b| a.0.total_cmp(&b.0));
    for q in [1, 5, 10, 25, 50, 75, 90, 95, 99] { println!("{q}% max {:.5} ", out[out.len() * q / 100].0) }
    println!("{} pieces", out.len());
    let mut kinds: BTreeMap<u32, Vec<f32>> = BTreeMap::new(); for o in &out { kinds.entry(o.5).or_default().push(o.0) }
    for (k, v) in kinds { println!("kind {k} n {} median {:.5} 90% {:.5} max {:.5}", v.len(), v[v.len()/2], v[v.len()*9/10], v[v.len()-1]) }
    for o in out.iter().rev().take(40) { println!("{o:?}") }
}
