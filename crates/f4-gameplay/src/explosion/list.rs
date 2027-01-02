//! All explosions that go on, and what they left behind for a while.

use f4_core::random::Random;
use f4_forms::{FormId, Forms};
use f4_save::people::{Explosions as Saved, ShortReference};
use f4_world::ReferenceKey;
use slotmap::{SlotMap, new_key_type};

use super::{Design, Event, Explosion, Moment, Rules, Spawn, Surroundings, Thrown};

new_key_type! {
    /// An explosion.
    pub struct ExplosionKey;
}

/// All explosions.
#[derive(Debug, Default)]
pub struct Explosions {
    explosions: SlotMap<ExplosionKey, Explosion>,
    /// In the order in which they go on.
    order: Vec<ExplosionKey>,
    /// Objects that explosions left behind, and that fade.
    fading: Vec<Fading>,
}

/// An object that fades after a while, and then is gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fading {
    /// The object.
    pub object: ReferenceKey,
    /// After how many seconds it begins to fade. It has begun if this is below 0.
    pub seconds: f32,
}

/// How far an object is that [fades](Fading).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fade {
    /// It is not there any more, or has nothing that could fade.
    Gone,
    /// Its model is not loaded yet.
    Loading,
    /// One sees it.
    Shown,
    /// Nothing of it is seen any more.
    Invisible,
}

/// What has to be done with an object that [fades](Fading).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FadeStep {
    /// It begins to fade.
    Begin,
    /// It is taken away.
    Remove,
}

/// What all explosions need to go on for a frame.
pub struct Frame<'a> {
    /// How many seconds pass.
    pub seconds: f32,
    /// The records.
    pub forms: &'a Forms,
    /// The settings.
    pub rules: &'a Rules,
    /// Where chance comes from.
    pub random: &'a mut Random,
}

impl Explosions {
    /// Lets something explode. Gives its key, and what flies out of it.
    pub fn explode(&mut self, design: Design, spawn: &Spawn, moment: &mut Moment<'_>) -> (ExplosionKey, Vec<Thrown>) {
        let (explosion, thrown) = Explosion::new(design, spawn, moment);
        (self.add(explosion), thrown)
    }

    /// Adds one that goes on already, as from a save.
    pub fn add(&mut self, explosion: Explosion) -> ExplosionKey {
        let key = self.explosions.insert(explosion);
        self.order.push(key);
        key
    }

    /// The explosion with this key, if it still goes on.
    pub fn get(&self, key: ExplosionKey) -> Option<&Explosion> {
        self.explosions.get(key)
    }

    /// The same, to change it.
    pub fn get_mut(&mut self, key: ExplosionKey) -> Option<&mut Explosion> {
        self.explosions.get_mut(key)
    }

    /// All of them, in the order in which they go on.
    pub fn iter(&self) -> impl Iterator<Item = (ExplosionKey, &Explosion)> {
        self.order.iter().filter_map(|&key| Some((key, self.explosions.get(key)?)))
    }

    /// Lets time pass for all of them. `handle` gets what each does.
    ///
    /// The last one takes the place of one that is over, so that the order changes.
    pub fn update(
        &mut self,
        frame: &mut Frame<'_>,
        surroundings: &mut dyn Surroundings,
        mut handle: impl FnMut(ExplosionKey, &Explosion, Event),
    ) {
        let mut events = Vec::new();
        let mut index = 0;
        while let Some(&key) = self.order.get(index) {
            let Some(explosion) = self.explosions.get_mut(key) else {
                self.order.swap_remove(index);
                continue;
            };
            if !explosion.has_ended {
                explosion.update(&mut Moment {
                    seconds: frame.seconds,
                    forms: frame.forms,
                    rules: frame.rules,
                    surroundings: &mut *surroundings,
                    random: &mut *frame.random,
                    events: &mut events,
                });
            }
            events.drain(..).for_each(|event| handle(key, explosion, event));
            if explosion.has_ended {
                self.explosions.remove(key);
                self.order.swap_remove(index);
            } else {
                index += 1;
            }
        }
    }

    /// Lets an object fade after some seconds.
    pub fn let_fade(&mut self, object: ReferenceKey, seconds: f32) {
        self.fading.push(Fading { object, seconds });
    }

    /// The objects that fade, as saves have them.
    pub fn fading(&self) -> &[Fading] {
        &self.fading
    }

    /// What saves have of explosions: only what fades. Explosions themselves are gone after loading, as in the original.
    /// `number` gives the number of a reference.
    pub fn to_save(&self, number: impl Fn(ReferenceKey) -> FormId) -> Saved {
        let references =
            self.fading.iter().map(|fading| ShortReference { reference: number(fading.object), timer: fading.seconds });
        Saved { references: references.collect() }
    }

    /// Takes over what a save says. `find` gives the reference with a number, if it is there.
    pub fn restore(&mut self, saved: &Saved, find: impl Fn(FormId) -> Option<ReferenceKey>) {
        self.clear();
        let fading = saved.references.iter().filter_map(|saved| {
            let object = find(saved.reference)?;
            Some(Fading { object, seconds: saved.timer })
        });
        self.fading.extend(fading);
    }

    /// Forgets all explosions and all that fades, as before a save is loaded.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Lets time pass for what fades. `look` says how far an object is, and `act` does what has to be done.
    pub fn fade(
        &mut self,
        seconds: f32,
        look: impl Fn(ReferenceKey) -> Fade,
        mut act: impl FnMut(ReferenceKey, FadeStep),
    ) {
        let mut index = 0;
        while let Some(fading) = self.fading.get_mut(index) {
            let stays = match look(fading.object) {
                Fade::Gone => false,
                Fade::Loading => true,
                Fade::Shown | Fade::Invisible if fading.seconds >= 0.0 => {
                    fading.seconds -= seconds;
                    if fading.seconds < 0.0 {
                        act(fading.object, FadeStep::Begin);
                    }
                    true
                }
                Fade::Shown => true,
                Fade::Invisible => {
                    act(fading.object, FadeStep::Remove);
                    false
                }
            };
            if stays {
                index += 1;
            } else {
                self.fading.swap_remove(index);
            }
        }
    }
}
