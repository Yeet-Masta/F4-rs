//! Joints of the owner's meshes, which can be changed before both worlds get them.

use std::ops::Range;

use f4_formats::{
    archive::Archive,
    hkx::{Object, Packfile},
    nif::{Block, Nif},
};
use f4_oracle::data;

/// The Havok data of a mesh that has joints.
#[derive(Clone)]
pub struct Sample {
    pub name: String,
    pub data: Vec<u8>,
}

/// What joints are in a file, by Havok's names. It is the same for one that breaks.
pub const BALL: &str = "hkpBallAndSocketConstraintData";
pub const HINGE: &str = "hkpHingeConstraintData";
pub const LIMITED_HINGE: &str = "hkpLimitedHingeConstraintData";
pub const LIMB: &str = "hkpRagdollConstraintData";
pub const SLIDER: &str = "hkpPrismaticConstraintData";
pub const ROD: &str = "hkpStiffSpringConstraintData";
/// What moves a joint by itself, and what lets one break.
pub const MOTOR: &str = "hkpPositionConstraintMotor";
pub const BREAKABLE: &str = "hknpBreakableConstraintData";

fn child<'a>(object: Object<'a>, name: &str) -> Object<'a> {
    object.get(name).and_then(|value| value.as_object()).unwrap_or_else(|| panic!("there is no {name}"))
}

/// The joints of a file, each with its description and what it is made of.
fn joints(file: &Packfile) -> Vec<(usize, &'static str, usize)> {
    let system = file.objects().find(|object| object.is_a("hknpPhysicsSystemData")).unwrap();
    let list = system.get("constraintCinfos").unwrap().as_list().unwrap();
    let joints = list.iter().map(|joint| {
        let joint = joint.as_object().unwrap();
        let mut data = child(joint, "constraintData");
        if data.class_name() == "hknpBreakableConstraintData" {
            data = child(data, "constraintData");
        }
        (joint.place(), data.class().unwrap().name, data.place())
    });
    joints.collect()
}

impl Sample {
    /// What kinds of joints it has.
    pub fn kinds(&self) -> Vec<&'static str> {
        joints(&Packfile::read(&self.data).unwrap()).into_iter().map(|(_, kind, _)| kind).collect()
    }

    /// Writes some bytes into a member of each joint of a kind. `path` leads to it from the data of the joint, as in
    /// `atoms`, `angLimit`, `minAngle`.
    pub fn change(&mut self, kind: &str, path: &[&str], bytes: impl Fn(usize) -> Vec<u8>) {
        let places: Vec<Range<usize>> = {
            let file = Packfile::read(&self.data).unwrap();
            let data = file.objects().filter(|object| object.class_name() == kind);
            let member = data.map(|data| {
                let (last, parents) = path.split_last().unwrap();
                let parent = parents.iter().fold(data, |object, name| child(object, name));
                let members = parent.class().unwrap().ancestry().flat_map(|class| class.members);
                let offset = members.into_iter().find(|member| member.name == *last).unwrap().offset;
                let start = start_of(&self.data, parent) + offset;
                start..self.data.len()
            });
            member.collect()
        };
        for (index, place) in places.into_iter().enumerate() {
            let bytes = bytes(index);
            self.data[place.start..place.start + bytes.len()].copy_from_slice(&bytes);
        }
    }

    pub fn set_number(&mut self, kind: &str, path: &[&str], number: f32) {
        self.change(kind, path, |_| number.to_le_bytes().to_vec());
    }

    /// Lets the second body of each joint be the world.
    pub fn hold_to_world(&mut self) {
        const SECOND: usize = 0xc;
        const WORLD: u32 = 0x7fff_ffff;

        let places: Vec<_> = {
            let file = Packfile::read(&self.data).unwrap();
            let system = file.objects().find(|object| object.is_a("hknpPhysicsSystemData")).unwrap();
            let list = system.get("constraintCinfos").unwrap().as_list().unwrap();
            list.iter().map(|joint| start_of(&self.data, joint.as_object().unwrap()) + SECOND).collect()
        };
        for place in places {
            self.data[place..place + 4].copy_from_slice(&WORLD.to_le_bytes());
        }
    }
}

/// Where an object begins in the whole file.
fn start_of(data: &[u8], object: Object) -> usize {
    let bytes = object.bytes().as_ptr() as usize;
    bytes - data.as_ptr() as usize
}

/// The data of all meshes of the base game that have joints of some kind, but no more than `most`.
pub fn with(kind: &str, most: usize) -> Vec<Sample> {
    with_all(&[kind], most)
}

/// The same for those that have objects of several classes. If `F4_ALL_JOINTS` is set, it takes all.
pub fn with_all(classes: &[&str], most: usize) -> Vec<Sample> {
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let most = if std::env::var_os("F4_ALL_JOINTS").is_some() { usize::MAX } else { most };
    let mut samples = Vec::new();
    for entry in archive.entries() {
        let name = data::path_of(entry).to_ascii_lowercase();
        if !name.ends_with(".nif") {
            continue;
        }
        let bytes = archive.read(entry).unwrap();
        // Most meshes have none, and reading them all takes long.
        let has = |bytes: &[u8]| {
            classes.iter().all(|class| bytes.windows(class.len()).any(|window| window == class.as_bytes()))
        };
        if !has(&bytes) {
            continue;
        }
        let Ok(mesh) = Nif::read(&bytes) else { continue };
        for block in &mesh.blocks {
            let Block::BhkPhysicsSystem(system) = block else { continue };
            let sample = Sample { name: name.to_string(), data: system.data.clone() };
            if has(&sample.data) {
                samples.push(sample);
            }
        }
        if samples.len() >= most {
            break;
        }
    }
    samples
}
