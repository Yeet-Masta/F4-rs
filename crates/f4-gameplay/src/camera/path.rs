//! Camera paths: lists of [shots](super::shot) for occasions, and which of them fits now.
//!
//! Paths form trees. A path is for what its parents are for, and more. Those with the same parent are tried one after
//! the other, in an order in which each names the one before it.

use std::collections::HashMap;

use f4_core::random::Random;
use f4_forms::{
    FormId, Link,
    camera::{CameraPath, CameraShot},
    condition::Conditions,
    form::Form,
    store::Forms,
};

/// All camera paths, in the order in which they are tried.
#[derive(Clone, Debug, Default)]
pub struct CameraPaths {
    /// The paths without a parent.
    roots: Vec<Link<CameraPath>>,
    /// The parts of each path that has some.
    parts: HashMap<FormId, Vec<Link<CameraPath>>>,
}

impl CameraPaths {
    /// The path for when no other has a shot.
    pub const FALLBACK: FormId = FormId(0x16);

    /// Puts the paths of all plugins into their order.
    pub fn new(forms: &Forms) -> Self {
        let mut paths = Self::default();
        for form in &forms.camera_paths {
            paths.add(forms, form);
        }
        paths
    }

    fn add(&mut self, forms: &Forms, form: &Form<CameraPath>) {
        let list = match form.data.parent.and_then(|parent| forms.get(parent)) {
            Some(parent) => self.parts.entry(parent.id).or_default(),
            None => &mut self.roots,
        };
        let place = match previous(forms, &form.data) {
            _ if form.is_deleted() => None,
            Some(previous) => list.iter().position(|&path| path == previous).map(|place| place + 1),
            None => Some(0),
        };
        let path = Link::new(form.id);
        list.insert(place.unwrap_or(list.len()), path);
        bring_next(forms, list, path);
    }

    /// The path to play now. `holds` says whether conditions are true.
    pub fn choose(
        &self,
        forms: &Forms,
        random: &mut Random,
        mut holds: impl FnMut(&Conditions) -> bool,
    ) -> Option<Link<CameraPath>> {
        let path = self.roots.iter().find_map(|&root| self.choose_part(forms, random, &mut holds, root))?;
        let data = &forms.get(path)?.data;
        // One would expect this the other way round, but the original plays nothing if such a path has shots.
        (data.flags & CameraPath::ALLOWS_NO_SHOTS == 0 || data.shots.is_empty()).then_some(path)
    }

    /// The path to play of one and all of its parts.
    pub fn choose_part(
        &self,
        forms: &Forms,
        random: &mut Random,
        holds: &mut dyn FnMut(&Conditions) -> bool,
        path: Link<CameraPath>,
    ) -> Option<Link<CameraPath>> {
        let form = forms.get(path).filter(|form| !form.is_deleted())?;
        if !holds(&form.data.conditions) {
            return None;
        }
        let mut parts = self.parts.get(&path.id).cloned().unwrap_or_default();
        if form.data.flags & CameraPath::RANDOM != 0 {
            for last in (1..parts.len()).rev() {
                parts.swap(last, random.below(last as u32 + 1) as usize);
            }
        }
        let part = parts.into_iter().find_map(|part| {
            self.choose_part(forms, random, holds, part).filter(|&part| shots(forms, part).any(|shot| holds(shot)))
        });
        let is_enough = form.data.flags & CameraPath::ALLOWS_NO_SHOTS != 0 || !form.data.shots.is_empty();
        part.or(is_enough.then_some(path))
    }
}

/// The path that is tried before another one, if it exists.
fn previous(forms: &Forms, path: &CameraPath) -> Option<Link<CameraPath>> {
    path.previous.filter(|&previous| forms.get(previous).is_some())
}

/// The conditions of the shots of a path.
fn shots(forms: &Forms, path: Link<CameraPath>) -> impl Iterator<Item = &Conditions> {
    let shots = forms.get(path).map_or(&[][..], |path| &path.data.shots);
    shots.iter().filter_map(|&shot: &Link<CameraShot>| Some(&forms.get(shot)?.data.conditions))
}

/// Moves the path that names `path` as the one before it behind that, and so on.
fn bring_next(forms: &Forms, list: &mut Vec<Link<CameraPath>>, mut path: Link<CameraPath>) {
    // If paths name each other in a circle, the original never ends.
    for _ in 0..list.len() {
        let names_it = |&other: &Link<CameraPath>| {
            other != path && forms.get(other).is_some_and(|form| previous(forms, &form.data) == Some(path))
        };
        let Some(from) = list.iter().position(names_it) else { return };
        let Some(place) = list.iter().position(|&other| other == path) else { return };
        if from == place + 1 {
            return;
        }
        let next = list.remove(from);
        list.insert(if from < place { place } else { place + 1 }, next);
        path = next;
    }
}
