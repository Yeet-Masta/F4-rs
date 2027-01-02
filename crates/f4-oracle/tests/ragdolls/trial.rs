use f4_animation::{Contents, Skeleton};
use f4_formats::hkx::Packfile;
use f4_oracle::{game::game, havok::{Bone, Controls, Track}};
use glam::{Quat, Vec3};
use crate::{files, original::Collision, twins};

#[test]
#[ignore]
fn list() {
    let game = game();
    let mut game = game;
    let behaviors = game.behaviors();
    for found in files::all() {
        let file = Packfile::read(&found.data).unwrap();
        let object = file.objects().find(|o| o.is_a("hknpRagdollData")).unwrap();
        let skeleton = Skeleton::read(object.get("skeleton").unwrap().as_object().unwrap()).unwrap();
        let folder = found.path.rsplit_once('\\').unwrap().0;
        let hkx: Vec<_> = behaviors.files().into_iter().filter(|p| p.rsplit_once('\\').unwrap().0 == folder).collect();
        let mut text = String::new();
        for path in hkx {
            let Some(data) = behaviors.file(path) else { continue };
            let Ok(file) = Packfile::read(&data) else { continue };
            let Ok(contents) = Contents::read(&file) else { continue };
            let mappers = file.objects().filter(|o| o.is_a("hkaSkeletonMapper")).count();
            let same = contents.skeletons.get(1).map(|s| s.bones().iter().map(|b| b.name).eq(skeleton.bones().iter().map(|b| b.name)));
            text += &format!(" {} skeletons {} mappers {mappers} same {same:?};", path.rsplit_once('\\').unwrap().1, contents.skeletons.len());
        }
        let map: Vec<_> = object.get("boneToBodyMap").unwrap().as_list().unwrap().iter().map(|v| v.as_integer().unwrap()).collect();
        let system = f4_scene::collision::system(&found.data).unwrap();
        let straight = map.iter().enumerate().all(|(i, b)| i as i64 == *b);
        let ordered = system.joints.iter().enumerate().all(|(i, j)| j.bodies.0 == i + 1);
        let parents = system.joints.iter().enumerate().all(|(i, j)| j.bodies.1 == skeleton.bones()[i + 1].parent);
        let fixed = system.bodies.iter().filter(|b| b.motion != f4_physics::body::Motion::Dynamic).count();
        let motors = system.joints.iter().filter(|j| j.motor.is_some()).count();
        println!("{} bones {} bodies {} joints {} motors {motors} not dynamic {fixed} map {straight} ordered {ordered} parents {parents}", found.path, skeleton.bones().len(), system.bodies.len(), system.joints.len());
        if !straight { println!("   {map:?}"); }
        if found.path.contains(r"character\characterassets\skeleton.nif") { 
            println!("{:?}\n{text}", skeleton.bones().iter().map(|b| (b.name.to_string(), b.parent)).collect::<Vec<_>>());
            let data = behaviors.file(r"Meshes\Actors\Character\CharacterAssets\skeleton.hkx").unwrap();
            let c = Contents::read(&Packfile::read(&data).unwrap()).unwrap();
            println!("{:?}", c.skeletons[1].bones().iter().map(|b| (b.name.to_string(), b.parent)).collect::<Vec<_>>());
        }
    }
}

#[test]
#[ignore]
fn trial() {
    let mut game = game();
    let game: &mut f4_oracle::game::Game = &mut game;
    let _ = game.behaviors();
    let found = files::all().iter().find(|f| f.path.ends_with(r"actors\character\characterassets\skeleton.nif")).unwrap();
    println!("{}", found.path);
    let theirs = Collision::load(game, &found.data);
    let mut person = { let b = game.behaviors(); 
        // the project borrows the game mutably only to start
        let b: f4_oracle::havok::Behaviors<'static> = unsafe { std::mem::transmute(b) };
        b.character(r"Actors\Character\RaiderProject.hkx").unwrap() };
    println!("has {}", person.has_ragdoll());
    let mut world = twins::world(game, false);
    for _ in 0..30 { person.step(1.0 / 60.0); }
    let ragdoll = unsafe { person.give_ragdoll((&raw mut *world.memory).cast(), theirs.address()) };
    let at = Bone { name: String::new(), translation: Vec3::new(0.0, 0.0, 100.0), rotation: Quat::IDENTITY, scale: Vec3::ONE };
    println!("before {:?}", &person.pose_of_ragdoll(&ragdoll)[..3]);
    let count = person.pose_of_ragdoll(&ragdoll).len();
    for track in [Track::Followed, Track::Begin, Track::Powered, Track::Place, Track::Held, Track::Put, Track::Blend] {
        println!("{track:?} {:?}", person.controls(track));
    }
    person.set_controls(Track::Powered, &Controls { part: 1.0, numbers: vec![100.0, 0.8, 1.0, 5.0, 0.2, 0.0, 0.0, 0.0], bones: vec![0; count] });
    person.drive(&ragdoll, &at, 0.0);
    println!("put {:?}", &person.pose_of_ragdoll(&ragdoll)[..3]);
    for step in 0..60 {
        person.drive(&ragdoll, &at, 1.0 / 60.0);
        twins::step(&mut world);
        if step % 20 == 0 { println!("step {step} {:?}", &person.pose_of_ragdoll(&ragdoll)[..2]); }
    }
    let (pose, place) = person.take_over(&ragdoll, &at);
    println!("{place:?} {:?}", &pose[..4]);
}

#[test]
#[ignore]
fn survey() {
    use std::collections::BTreeMap;
    use f4_formats::hkx::{Object, Value};
    let mut game = game();
    let behaviors = game.behaviors();
    let mut seen: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut add = |line: String, path: &str| { let e = seen.entry(line).or_insert((0, path.to_owned())); e.0 += 1; };
    fn show(o: Object, names: &[&str]) -> String {
        names.iter().map(|n| {
            let mut value = Some(Value::Struct(o));
            for part in n.split('/') { value = match value { Some(Value::Struct(s)) => s.get(part), _ => None }; }
            let text = match value { Some(Value::Link(Some(l))) => format!("{}#{}", l.class_name(), ["boneIndices","boneWeights"].iter().find_map(|n| l.get(n)).and_then(|l| l.as_list()).map_or(0, |l| l.len())), v => format!("{v:?}").chars().take(60).collect() };
            format!("{}={text} ", n.rsplit('/').next().unwrap())
        }).collect()
    }
    for path in behaviors.files() {
        if !path.ends_with(".hkx") || path.contains(r"\animations\") { continue }
        let Some(data) = behaviors.file(path) else { continue };
        let Ok(file) = Packfile::read(&data) else { continue };
        for o in file.objects() {
            let class = o.class_name();
            let members: &[&str] = match class {
                "hkbPoweredRagdollControlsModifier" => &["enable","controlData/maxForce","controlData/tau","controlData/damping","controlData/proportionalRecoveryVelocity","controlData/constantRecoveryVelocity","bones","boneWeights","worldFromModelModeData/mode","worldFromModelModeData/poseMatchingBone0","worldFromModelModeData/poseMatchingBone1","worldFromModelModeData/poseMatchingBone2","animationBlendFraction"],
                "hkbRigidBodyRagdollControlsModifier" => &["enable","bones","controlData/durationToBlend","animationBlendFraction","controlData/keyFrameControlData/hierarchyGain","controlData/keyFrameControlData/velocityDamping","controlData/keyFrameControlData/accelerationGain","controlData/keyFrameControlData/velocityGain","controlData/keyFrameControlData/positionGain","controlData/keyFrameControlData/positionMaxLinearVelocity","controlData/keyFrameControlData/positionMaxAngularVelocity","controlData/keyFrameControlData/snapGain","controlData/keyFrameControlData/snapMaxLinearVelocity","controlData/keyFrameControlData/snapMaxAngularVelocity","controlData/keyFrameControlData/snapMaxLinearDistance","controlData/keyFrameControlData/snapMaxAngularDistance"],
                "hkbKeyframeBonesModifier" => &["enable","keyframeInfo","keyframedBonesList"],
                "hkbGetUpModifier" => &["enable","groundNormal","duration","alignWithGroundDuration","rootBoneIndex","otherBoneIndex","anotherBoneIndex"],
                "hkbPoseMatchingGenerator" => &["worldFromModelRotation","blendSpeed","minSpeedToSwitch","minSwitchTimeNoError","minSwitchTimeFullError","startPlayingEventId","startMatchingEventId","rootBoneIndex","otherBoneIndex","anotherBoneIndex","pelvisIndex","mode"],
                "BSRagdollContactListenerModifier" => &["enable","contactEvent/id","contactEvent/payload","bones"],
                "hkbCharacterData" => &["modelUpMS", "modelForwardMS", "scale"],
                _ => continue,
            };
            let mut line = format!("{class}: {}", show(o, members));
            if let Some(Value::Link(Some(set))) = o.get("variableBindingSet") {
                for b in set.get("bindings").unwrap().as_list().unwrap().iter() {
                    if let Value::Struct(b) = b { line += &format!("[{}]", show(b, &["memberPath"])); }
                }
            }
            add(line, path);
        }
        for o in file.objects().filter(|o| o.class_name() == "hkbCharacterStringData") {
            add(format!("strings: same {}", format!("{:?}", o.get("rigName")) == format!("{:?}", o.get("ragdollName"))), path);
            if format!("{:?}", o.get("rigName")) != format!("{:?}", o.get("ragdollName")) { add(format!("  {}", show(o, &["rigName","ragdollName"])), path); }
        }
    }
    for (line, (count, path)) in seen { println!("{count} {line} {path}"); }
}
