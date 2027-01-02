//! Projects, which are a graph with the character that it is for, and graphs that are added to them.

use std::sync::Arc;

use f4_core::name::Name;
use f4_formats::{Result, hkx::Packfile};
use glam::{Vec3, Vec4Swizzles};

use super::{
    family::{Family, Files, Folders, Listed, file_name, join, required, split},
    feet::{FeetInfo, HandsInfo},
    names::{EventId, Names},
    node::Listens,
    read,
};
use crate::{
    members::Members,
    mirror::Mirror,
    ragdoll::{Mappings, Ragdoll},
    skeleton::Skeleton,
};

/// The graph of a character, a creature or a thing.
#[derive(Clone, Debug)]
pub struct Project {
    pub(super) family: Arc<Family>,
    pub(super) listens: Listens,
    pub(super) properties: Arc<Properties>,
    pub(super) mirrored: Arc<[EventId]>,
    pub(super) body: Arc<Body>,
}

/// The bones that the clips of a character move.
#[derive(Clone, Debug)]
pub(super) struct Body {
    pub skeleton: Skeleton,
    /// What swaps left and right for some clips.
    pub mirror: Option<Mirror>,
    /// What the feet need to stand on the ground, and the hands to hold something.
    pub feet: Option<FeetInfo>,
    pub hands: Option<HandsInfo>,
    /// How the bones of the ragdoll follow from these, for those who can have one.
    pub ragdoll: Option<Mappings>,
    /// Where up is for the character.
    pub up: Vec3,
}

/// A graph that can be [added](super::Graph::add) to others, such as the one for walking or for a weapon.
#[derive(Clone, Debug)]
pub struct Behavior(pub(super) Arc<Family>);

/// Numbers of a character that graphs can read.
#[derive(Clone, Debug, Default)]
pub(super) struct Properties {
    names: Names,
    values: Vec<i32>,
    /// Weights of bones, by the values of properties that stand for them.
    weights: Vec<Option<Arc<[f32]>>>,
    /// The numbers of bones, in the same way.
    bones: Vec<Option<Arc<[i16]>>>,
}

impl Properties {
    fn read(character: Members, strings: Members) -> Result<Self> {
        let mut properties = Self::default();
        let Some(values) = character.object("characterPropertyValues")? else { return Ok(properties) };
        for value in Members(values).list("variantVariableValues")?.iter() {
            let of_class = |class| value.as_object().filter(|object| object.is_a(class)).map(Members);
            properties.weights.push(of_class("hkbBoneWeightArray").map(read::bone_weights).transpose()?);
            properties.bones.push(of_class("hkbBoneIndexArray").map(read::bone_numbers).transpose()?);
        }
        let values = Members(values).objects("wordVariableValues")?;
        for (name, value) in strings.texts("characterPropertyNames")?.iter().zip(values) {
            let value = Members(value).integer("value")?;
            if properties.names.add(name) as usize == properties.values.len() {
                // All 32 bits count, whatever they mean.
                properties.values.push(value as i32);
            }
        }
        Ok(properties)
    }

    /// The bits of a property.
    pub fn get(&self, name: &str) -> Option<i32> {
        self.values.get(self.names.find(name)? as usize).copied()
    }

    /// The weights of bones that the value of a property stands for.
    pub fn weights(&self, value: i32) -> Option<&Arc<[f32]>> {
        self.weights.get(usize::try_from(value).ok()?)?.as_ref()
    }

    /// The numbers of bones that the value of a property stands for.
    pub fn bones(&self, value: i32) -> Option<&Arc<[i16]>> {
        self.bones.get(usize::try_from(value).ok()?)?.as_ref()
    }
}

/// The event that stands for each one if left and right change places.
fn mirror(events: &Names, pairs: &[(String, String)]) -> Arc<[EventId]> {
    /// Stands for the first of a pair while the second takes its place.
    const MARK: &str = "\u{0}";
    let mut mirrored: Vec<_> = (0..events.len() as u32).map(EventId).collect();
    for (number, name) in (0..).zip(events.iter()) {
        let mut other = name.to_owned();
        for (one, two) in pairs.iter().filter(|(one, two)| !one.is_empty() && !two.is_empty()) {
            other = other.replace(one, MARK).replace(two, one).replace(MARK, two);
        }
        if let Some(other) = events.exactly(&other) {
            mirrored[number as usize] = EventId(other);
            mirrored[other as usize] = EventId(number);
        }
    }
    mirrored.into()
}

fn first<'a>(file: &'a Packfile, class: &str) -> Result<Members<'a>> {
    let found = file.objects().find(|object| object.class_name() == class);
    let missing = || f4_formats::Error::Invalid { position: 0, problem: format!("no {class}") };
    found.map(Members).ok_or_else(missing)
}

/// The first skeleton of a file. Another one after it is for the ragdoll.
fn skeleton(path: &str, files: &mut Files) -> Result<Skeleton> {
    let data = required(files, path)?;
    let file = Packfile::read(&data)?;
    first(&file, "hkaSkeleton").and_then(|skeleton| Skeleton::read(skeleton.0))
}

impl Project {
    /// Loads a project by its path below `Meshes`, such as `Actors\Brahmin\BrahminProject.hkx`. `files` reads files by such
    /// paths, and gives nothing for those that are missing.
    ///
    /// # Errors
    ///
    /// If its own files are missing, or if a file is damaged. Animations may be missing: the pose at rest stands for them,
    /// as it does for those of an unknown kind of compression.
    pub fn load(path: &str, files: &mut Files) -> Result<Self> {
        let (folder, _) = split(path);
        let data = required(files, path)?;
        let file = Packfile::read(&data)?;
        let project = first(&file, "hkbProjectData")?;
        let listens = read::listens(project.integer("defaultEventMode")?).unwrap_or(Listens::Both);
        let names = first(&file, "hkbProjectStringData")?;
        let characters = names.texts("characterFilenames")?;
        let character = characters.first().ok_or_else(|| names.invalid("a project without a character"))?;

        let data = required(files, &join(folder, character))?;
        let file = Packfile::read(&data)?;
        let strings = first(&file, "hkbCharacterStringData")?;
        let character = first(&file, "hkbCharacterData")?;
        let properties = Properties::read(character, strings)?;
        let skeleton = skeleton(&join(folder, &strings.text("rigName")?), files)?;
        let swap = character.object("mirroredSkeletonInfo")?;
        let swap = swap.map(|swap| Mirror::read(swap, &skeleton)).transpose()?;
        let feet = character.object("footIkDriverInfo")?.map(Members);
        let feet = feet.map(|feet| FeetInfo::read(feet, character, &skeleton)).transpose()?;
        let hands = character.object("handIkDriverInfo")?.map(Members);
        let hands = hands.map(|hands| HandsInfo::read(hands, &skeleton)).transpose()?;
        let up = character.vector("modelUpMS")?.xyz();
        let ragdoll = strings.text("ragdollName")?;
        let ragdoll = if ragdoll.is_empty() { None } else { Some(required(files, &join(folder, &ragdoll))?) };
        let ragdoll = ragdoll.map(|data| Mappings::read(&Packfile::read(&data)?)).transpose()?.flatten();
        let body = Arc::new(Body { skeleton, mirror: swap, feet, hands, ragdoll, up });
        let sides = ["mirroredSyncPointSubstringsA", "mirroredSyncPointSubstringsB"].map(|name| strings.texts(name));
        let [one, two] = sides;
        let pairs: Vec<_> = one?.into_iter().zip(two?).collect();
        let graph = join(folder, &strings.text("behaviorFilename")?);

        let mut animations = Listed::new();
        for bundle in strings.objects("animationBundleNameData")? {
            let listed = Members(bundle).texts("assetNames")?;
            animations.extend(listed.into_iter().map(|path| (file_name(&path), path)));
        }
        let family = Family::load(&graph, Folders::Project { folder, animations: &animations }, files)?;
        let mirrored = mirror(&family.events, &pairs);
        Ok(Self { family: Arc::new(family), listens, properties: Arc::new(properties), mirrored, body })
    }

    /// The bones that [`Graph::play`](super::Graph::play) gives places for.
    #[must_use]
    pub fn skeleton(&self) -> &Skeleton {
        &self.body.skeleton
    }

    /// The ragdoll of a character whose mesh has one. `data` is that of the `bhkRagdollSystem` in the mesh, and `body_of`
    /// gives the number of the body that the mesh ties to a bone.
    ///
    /// There is none if the character cannot have one, or if a bone that it needs has no body.
    ///
    /// # Errors
    ///
    /// If the data is damaged, or does not fit the bones of the character.
    pub fn ragdoll(&self, data: &Packfile, body_of: &dyn Fn(Name) -> Option<usize>) -> Result<Option<Ragdoll>> {
        let Body { ragdoll: Some(mappings), up, .. } = &*self.body else { return Ok(None) };
        Ragdoll::read(mappings, *up, data, body_of)
    }
}

impl Behavior {
    /// Loads a graph by its path below `Meshes`. Each animation is taken from the first of the `animations` folders that
    /// has it, whatever folder the graph names.
    ///
    /// # Errors
    ///
    /// Like [`Project::load`].
    pub fn load(path: &str, animations: &[&str], files: &mut Files) -> Result<Self> {
        let (graphs, _) = split(path);
        Ok(Self(Arc::new(Family::load(path, Folders::Added { graphs, animations }, files)?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_and_right_change_places() {
        let mut events = Names::default();
        for name in ["FootLeft", "FootRight", "Both", "HandLeft"] {
            events.add(name);
        }
        let mirrored = mirror(&events, &[("Left".into(), "Right".into())]);
        assert_eq!(mirrored.iter().map(|event| event.0).collect::<Vec<_>>(), [1, 0, 2, 3]);
    }
}
