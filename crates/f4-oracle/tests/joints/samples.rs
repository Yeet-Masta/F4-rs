//! Joints of the owner's meshes, which can be changed before both worlds get them.

use std::{num::NonZero, ops::Range, sync::LazyLock};

use f4_formats::{
    archive::{Archive, Entry},
    hkx::{Object, Packfile},
    nif::{Block, Nif},
};
use f4_oracle::data;

const MESHES: &str = "Fallout4 - Meshes.ba2";

/// The Havok data of a mesh that has joints.
#[derive(Clone)]
pub struct Sample {
    pub data: Vec<u8>,
}

/// What joints are in a file, by Havok's names. It is the same for one that breaks.
pub const BALL: &str = "hkpBallAndSocketConstraintData";
pub const HINGE: &str = "hkpHingeConstraintData";
pub const LIMITED_HINGE: &str = "hkpLimitedHingeConstraintData";
pub const LIMB: &str = "hkpRagdollConstraintData";
pub const SLIDER: &str = "hkpPrismaticConstraintData";
pub const ROD: &str = "hkpStiffSpringConstraintData";
pub const KINDS: [&str; 6] = [BALL, HINGE, LIMITED_HINGE, LIMB, SLIDER, ROD];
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

/// The data of meshes of the base game that have joints of some kind, but no more than `most`.
pub fn with(kind: &str, most: usize) -> Vec<Sample> {
    with_all(&[kind], most)
}

/// The data of a mesh of the base game that has joints, by the name of its file.
pub fn of_mesh(name: &str) -> Sample {
    let archive = Archive::open(data::folder().join(MESHES)).unwrap();
    let file = format!("\\{name}.nif").to_ascii_lowercase();
    let is_it = |entry: &&Entry| data::path_of(entry).to_ascii_lowercase().ends_with(&file);
    let mut samples = archive.entries().iter().filter(is_it).flat_map(|entry| samples_of(&archive, entry));
    samples.next().unwrap_or_else(|| panic!("{name} has no joints"))
}

/// The same for those that have objects of several classes. If `F4_ALL_JOINTS` is set, it takes all.
pub fn with_all(classes: &[&str], most: usize) -> Vec<Sample> {
    static ALL: LazyLock<Vec<Sample>> = LazyLock::new(all);

    let most = if std::env::var_os("F4_ALL_JOINTS").is_some() { usize::MAX } else { most };
    let fits = |sample: &&Sample| classes.iter().all(|class| has(&sample.data, class));
    ALL.iter().filter(fits).take(most).cloned().collect()
}

/// Whether a file names a class.
fn has(file: &[u8], class: &str) -> bool {
    file.windows(class.len()).any(|window| window == class.as_bytes())
}

/// All meshes with joints, in the order of their archive.
fn all() -> Vec<Sample> {
    let archive = Archive::open(data::folder().join(MESHES)).unwrap();
    let is_mesh = |entry: &&Entry| data::path_of(entry).to_ascii_lowercase().ends_with(".nif");
    let entries: Vec<_> = archive.entries().iter().filter(is_mesh).collect();
    let threads = std::thread::available_parallelism().map_or(1, NonZero::get);
    let (archive, parts) = (&archive, entries.chunks(entries.len().div_ceil(threads)));
    std::thread::scope(|scope| {
        let read = |part: &[&Entry]| part.iter().flat_map(|entry| samples_of(archive, entry)).collect::<Vec<_>>();
        let parts: Vec<_> = parts.map(|part| scope.spawn(move || read(part))).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
    })
}

fn samples_of(archive: &Archive, entry: &Entry) -> Vec<Sample> {
    /// All kinds of joints have this in the names of their classes.
    const JOINT: &str = "ConstraintData";

    let bytes = archive.read(entry).unwrap();
    // Most meshes have none. Some are of newer versions, which the game does not read either.
    let mesh = has(&bytes, JOINT).then(|| Nif::read(&bytes).ok()).flatten();
    let blocks = mesh.map(|mesh| mesh.blocks).unwrap_or_default();
    let systems = blocks.into_iter().filter_map(|block| match block {
        Block::BhkPhysicsSystem(system) if has(&system.data, JOINT) => Some(system.data),
        _ => None,
    });
    systems.map(|data| Sample { data: data.to_vec() }).collect()
}
