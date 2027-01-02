//! Census, temporary.
use f4_formats::nif::{Block, Nif};
use f4_oracle::data::check_archived;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
};

#[test]
#[ignore = "needs the game's files"]
fn census() {
    let all: Mutex<BTreeMap<String, (usize, BTreeSet<String>)>> = Mutex::default();
    check_archived(".nif", |entry, contents| {
        if !contents.windows(16).any(|b| b == b"NiParticleSystem") {
            return Ok(());
        }
        let mesh = Nif::read(&contents).map_err(|e| e.to_string())?;
        let path = entry.path.clone().unwrap_or_default();
        let mut add = |what: String| {
            let mut all = all.lock().unwrap();
            let e = all.entry(what).or_default();
            e.0 += 1;
            e.1.insert(path.to_string());
        };
        for block in &mesh.blocks {
            let kind = block.kind();
            if kind.contains("PSys") || kind.contains("article") || block.modifier().is_some() {
                add(format!("block {kind}"));
            }
            match block {
                Block::BSMasterParticleSystem(m) => add(format!("master {:?}", m.max_emitters)),
                Block::BSPSysMultiTargetEmitterCtlr(c) => {
                    let c = &c.controller;
                    add(format!(
                        "multi vis {} rate {}",
                        mesh.get(c.visibility).map_or("-", |b| b.kind()),
                        mesh.get(c.controller.controller.interpolator).map_or("-", |b| b.kind())
                    ));
                }
                Block::NiPSysEmitterCtlr(c) => {
                    let managed = c.controller.controller.controller.flags & 32 != 0;
                    let vis = match mesh.get(c.visibility) {
                        Some(Block::NiBoolInterpolator(i)) => format!(
                            "bool {} keys {}",
                            i.value,
                            match mesh.get(i.keys) {
                                Some(Block::NiBoolData(k)) => k.keys.len().min(3).to_string(),
                                _ => "none".into(),
                            }
                        ),
                        b => b.map_or("-", |b| b.kind()).to_owned(),
                    };
                    let rate = match mesh.get(c.controller.controller.interpolator) {
                        Some(Block::NiFloatInterpolator(i)) => format!(
                            "float {} keys {}",
                            i.value == f32::MIN,
                            match mesh.get(i.keys) {
                                Some(Block::NiFloatData(k)) => k.keys.len().min(3).to_string(),
                                _ => "none".into(),
                            }
                        ),
                        b => b.map_or("-", |b| b.kind()).to_owned(),
                    };
                    add(format!("emitterctlr managed {managed} vis {vis} rate {rate}"));
                }
                Block::NiPSysMeshEmitter(e) => {
                    let skinned = e
                        .shapes
                        .iter()
                        .filter(|s| mesh.get(**s).and_then(|b| b.shape()).is_some_and(|s| s.geometry.skin.0.is_some()))
                        .count();
                    let positions = e
                        .shapes
                        .iter()
                        .filter(|s| {
                            mesh.get(**s).and_then(|b| b.shape()).is_some_and(|s| {
                                s.geometry
                                    .placed
                                    .object
                                    .extra_data
                                    .iter()
                                    .any(|x| matches!(mesh.get(*x), Some(Block::BSPositionData(_))))
                            })
                        })
                        .count();
                    add(format!(
                        "meshemitter origin {} velocity {} shapes {} skinned {} positions {}",
                        e.origin,
                        e.velocity,
                        e.shapes.len().min(2),
                        skinned.min(2),
                        positions.min(2)
                    ));
                }
                Block::NiPSysAgeDeathModifier(a) => {
                    add(format!("age spawn {} spawner {}", a.spawn, a.spawner.0.is_some()))
                }
                Block::NiPSysPlanarCollider(a) => {
                    add(format!("collider spawn {} {}", a.collider.spawn, a.collider.spawner.0.is_some()))
                }
                Block::NiPSysSphericalCollider(a) => {
                    add(format!("collider spawn {} {}", a.collider.spawn, a.collider.spawner.0.is_some()))
                }
                Block::BSPSysInheritVelocityModifier(i) => {
                    add(format!("inherit object {} active {}", i.object.0.is_some(), i.modifier.active))
                }
                Block::NiPSysData(d) => {
                    if d.aspect_flags & 2 != 0 {
                        add(format!("flag2 angles {} rot {}", d.parts.angles, d.parts.rotations))
                    }
                }
                Block::NiParticleSystem(s) => {
                    for m in &s.modifiers {
                        if let Some(b) = mesh.get(*m) {
                            add(format!("system with {}", b.kind()));
                        } else {
                            add("system with missing".into());
                        }
                    }
                    let mut c = s.geometry.placed.object.controller;
                    let mut seen = vec![];
                    while let Some(b) = mesh.get(c) {
                        seen.push(b.kind());
                        let Some(n) = b.controller() else { break };
                        c = n.next;
                        if seen.len() > 50 {
                            break;
                        }
                    }
                    for (i, k) in seen.iter().enumerate() {
                        if seen[..i].contains(&"NiPSysUpdateCtlr") {
                            add(format!("AFTER UPDATE {k}"));
                        }
                        if *k == "NiPSysEmitterCtlr" && seen[..i].contains(&"NiPSysUpdateCtlr") {
                            add("emitterctlr after update".into());
                        }
                    }
                    if s.geometry.placed.object.extra_data.iter().any(|x| x.0.is_some()) {
                        add("system with extra".into());
                    }
                    add(format!("worldspace {} scale1 {}", s.world_space, s.geometry.placed.transform.scale == 1.0));
                    add(format!("skinned system {}", s.geometry.skin.0.is_some()));
                }
                _ => {}
            }
        }
        Ok(())
    });
    for (k, (n, files)) in all.into_inner().unwrap() {
        println!("{n:6} {:5} {k}   {}", files.len(), files.iter().next().unwrap());
    }
}
