//! Debris around the player, with everything that it needs from the rest of the game.
//!
//! [`f4_gameplay::debris`] says which pieces there are and how they move. This reads its files beside the frame, tells it
//! which bodies are around and what was hit, and gives the pieces to whoever draws them.

mod material;
#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::Instant,
};

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::Nif;
use f4_forms::{Forms, Link, impact::ImpactSet, physics::MaterialType};
use f4_gameplay::{
    debris::{self, Explosion, Hit, List, Model, Near, Obstruction, Preferences, Shot, Surroundings, ray},
    impact::{Contact, impact_on},
};
use f4_physics::{Bounds, Sought, World, debris::PieceKey};
use f4_platform::files::{Files, in_folder};
use glam::Vec3;

pub use self::material::Materials;
use crate::game::Sources;

/// All debris around the player. The usual one is off, and then nothing here does anything.
pub struct Debris {
    state: State,
    /// Where each piece was in the last picture.
    last: HashMap<PieceKey, Transform>,
    dice: Random,
    /// What could not be read.
    pub problems: Vec<String>,
}

enum State {
    Off,
    /// Another thread reads the files. What is hit meanwhile makes no debris.
    Loading(Receiver<Loaded>),
    On(Box<Loaded>),
}

/// What another thread has read.
struct Loaded {
    debris: debris::Debris,
    materials: Materials,
    problems: Vec<String>,
}

/// A frame in which time goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// How long it is.
    pub seconds: f32,
    /// How fast time goes by, compared with the usual.
    pub time_scale: f32,
    /// Where the player is.
    pub player: Vec3,
}

/// What has hit something, as far as debris asks for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bullet<'a> {
    /// What the weapon, or else the effect of the spell, does to the materials that it hits.
    pub impacts: Link<ImpactSet>,
    /// The force of the projectile, by its record. There are as many pieces.
    pub force: f32,
    /// How large the mark is that it leaves, or 0 without one.
    pub mark: f32,
    /// Where it was flying to.
    pub way: Vec3,
    /// The name of what it hit, which is empty for what has none.
    pub thing: &'a str,
    /// What it hit, if that is not what the body there is made of: people have the material of their blood.
    pub material: Option<Link<MaterialType>>,
}

/// All pieces of a model that one can see.
#[derive(Clone, Debug, PartialEq)]
pub struct Pieces<'a> {
    /// The path of the model.
    pub model: &'a str,
    /// Where each piece is, and where it was in the last picture. What is new was there already.
    pub places: Vec<[Transform; 2]>,
}

impl Default for Debris {
    fn default() -> Self {
        const SEED: u32 = 1;
        Self { state: State::Off, last: HashMap::new(), dice: Random::new(SEED), problems: Vec::new() }
    }
}

impl Debris {
    /// Debris by the list in a file, which is `nvdebris.txt` in the folder of the game.
    ///
    /// Another thread reads that and the models, unless the preferences have debris off. Until it is done, there is none.
    pub fn new(preferences: Preferences, list: PathBuf, sources: Sources) -> Self {
        if !preferences.is_on {
            return Self::default();
        }
        let (result, loading) = mpsc::channel();
        // If nobody wants it any more when it is done, it is dropped there.
        thread::spawn(move || _ = result.send(Loaded::read(preferences, &list, &sources)));
        Self { state: State::Loading(loading), ..Self::default() }
    }

    /// Waits until everything is read, for those who have no next frame, such as tests.
    pub fn wait(&mut self) {
        if let State::Loading(loading) = &self.state {
            let loaded = loading.recv().ok();
            self.take(loaded);
        }
    }

    /// Something flew against a body, which may make debris. `hit` is what a ray or a sweep has found there.
    ///
    /// As in the original, there is none if the material has no effect, or one that is not that of a bullet.
    pub fn hit(&mut self, bullet: &Bullet<'_>, hit: &f4_physics::Hit, (world, forms): (&World, &Forms)) {
        if let State::On(loaded) = &mut self.state
            && let Some(hit) = loaded.materials.debris_of(bullet, hit, (world, forms))
        {
            loaded.debris.hit(hit);
        }
    }

    /// Somebody was hit with a weapon in the hand, see [`Hit::by_blow`].
    pub fn blow(&mut self, hit: Hit) {
        if let State::On(loaded) = &mut self.state {
            loaded.debris.hit(hit);
        }
    }

    /// Something exploded.
    pub fn explode(&mut self, explosion: Explosion) {
        if let State::On(loaded) = &mut self.state {
            loaded.debris.explode(explosion);
        }
    }

    /// Somebody fired a weapon.
    pub fn shoot(&mut self, shot: Shot) {
        if let State::On(loaded) = &mut self.state {
            loaded.debris.shoot(shot);
        }
    }

    /// Takes all debris away, as when the player comes into another world.
    pub fn clear(&mut self) {
        self.last.clear();
        if let State::On(loaded) = &mut self.state {
            loaded.debris.clear();
        }
    }

    /// Lets time go on among the bodies of a world.
    pub fn go_on(&mut self, Moment { seconds, time_scale, player }: Moment, world: &World) {
        if let State::Loading(loading) = &self.state {
            match loading.try_recv() {
                Ok(loaded) => self.take(Some(loaded)),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.take(None),
            }
        }
        let State::On(loaded) = &mut self.state else { return };
        let begin = Instant::now();
        loaded.debris.frame(debris::Moment {
            seconds,
            time_scale,
            player,
            surroundings: &Bodies(world),
            look: &|from, to| obstruction(world, from, to),
            random: &mut self.dice,
        });
        loaded.debris.took(begin.elapsed().as_secs_f32());
    }

    /// Everything that is to be seen in a picture, in the order of the list. This is to be asked once for each picture, as
    /// it remembers where pieces are for the next one.
    pub fn pieces(&mut self) -> Vec<Pieces<'_>> {
        let State::On(loaded) = &self.state else { return Vec::new() };
        // Both lists have the oldest piece of each model first.
        let mut keys = BTreeMap::<usize, Vec<PieceKey>>::new();
        for (key, design, _) in loaded.debris.states() {
            keys.entry(design).or_default().push(key);
        }
        let mut now = HashMap::new();
        let all = loaded.debris.instances().into_iter().zip(keys.into_values()).map(|(instances, keys)| {
            let places = keys.into_iter().zip(instances.places).map(|(key, place)| {
                now.insert(key, place);
                [place, self.last.get(&key).copied().unwrap_or(place)]
            });
            Pieces { model: instances.model, places: places.collect() }
        });
        let all = all.collect();
        self.last = now;
        all
    }

    fn take(&mut self, loaded: Option<Loaded>) {
        self.state = match loaded {
            Some(mut loaded) => {
                self.problems.append(&mut loaded.problems);
                State::On(Box::new(loaded))
            }
            // The thread is gone without a result.
            None => State::Off,
        };
    }
}

impl Loaded {
    fn read(preferences: Preferences, list: &Path, Sources { forms, files, .. }: &Sources) -> Self {
        let mut problems = Vec::new();
        let text = fs::read(list).unwrap_or_else(|error| {
            problems.push(format!("{}: {error}", list.display()));
            Vec::new()
        });
        let list = List::read(&String::from_utf8_lossy(&text));
        let load = |path: &str| model(path, files).map_err(|error| problems.push(format!("{path}: {error}"))).ok();
        let debris = debris::Debris::new(preferences, list, load);
        Self { debris, materials: Materials::new(forms), problems }
    }
}

/// The model of a piece, by its path in the folder `Meshes`.
fn model(path: &str, files: &Files) -> f4_formats::Result<Model> {
    let model = Model::of(&Nif::read(&files.read(&in_folder(path, r"Meshes\"))?)?);
    if model.triangles.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "a model without triangles").into());
    }
    Ok(model)
}

/// The bodies of a world. None of them moves yet, so each was in the same place before.
struct Bodies<'a>(&'a World);

impl Surroundings for Bodies<'_> {
    fn each_body(&self, bounds: Bounds, each: &mut dyn FnMut(Near<'_>)) {
        let Self(world) = *self;
        let mut bodies = Vec::new();
        world.bodies_in(bounds, Sought { layers: Some(u64::MAX), ..Sought::default() }, &mut bodies);
        for key in bodies {
            let Some(((shape, _), place)) = world.shape(key).zip(world.place_of(key)) else { continue };
            let filter = world.filter(key).unwrap_or_default();
            let is_trigger = world.layers().triggers.checked_shr(filter.layer.into()).is_some_and(|bits| bits & 1 == 1);
            // Questions have just found it.
            each(Near { key, shape, place, last_place: place, filter, is_trigger, is_shown: true });
        }
    }
}

/// What is between a surface and the place where a piece wants to begin.
fn obstruction(world: &World, from: Vec3, to: Vec3) -> Option<Obstruction> {
    let hit = world.ray(&ray(from, to))?;
    Some(Obstruction { fraction: hit.distance / from.distance(to), normal: hit.normal })
}

impl Materials {
    /// The debris of a hit, if anything flies off what was hit.
    fn debris_of(&self, bullet: &Bullet<'_>, hit: &f4_physics::Hit, (world, forms): (&World, &Forms)) -> Option<Hit> {
        let &Bullet { impacts, force, mark, way, thing, .. } = bullet;
        let material = bullet.material.or_else(|| self.of_surface(hit.surface))?;
        let impact = &forms.get(impact_on(forms, impacts, material)?)?.data;
        let words = [impact.model.path.as_deref()?, &forms.get(material)?.data.name, thing];
        let is_from_behind = world.is_back(hit);
        let direction = Contact { path: way, normal: hit.normal, is_from_behind }.effect_direction(impact.direction);
        Hit::by_projectile(words, force, mark, hit.point, direction, is_from_behind)
    }
}
