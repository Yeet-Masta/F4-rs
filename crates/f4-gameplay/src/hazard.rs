//! Hazards: places that stay and hurt, such as fire, gas and radiation.
//!
//! [`Hazards`] holds all of them. A new one is [left out](Hazards::spawn) if there is one like it near, or if the last one
//! is too new. In each frame each lives on:
//!
//! 1. It waits until its model is there and its cell is loaded. Then it falls to the ground, if it is such a one, and one
//!    sees and hears it.
//! 2. Each time that its interval is over, its spell works on everybody [in its radius](Event::Cast).
//! 3. When its time is up, its model stops, which may take a while. Then it is gone.
//!
//! What is around a hazard comes from [`Surroundings`]. What it does goes out as a list of [`Event`]s.

mod life;
mod spawn;
#[cfg(test)]
mod tests;

use bitflags::bitflags;
use f4_core::settings::settings;
use f4_forms::{Any, FormId, Forms, Link, explosion::Hazard as Record};
use f4_save::projectile::Danger;
use f4_world::ReferenceKey;
use glam::{Mat3, Vec3};
use slotmap::{SlotMap, new_key_type};

pub use self::spawn::{DualCast, FromSpell, Spawn};

new_key_type! {
    /// A hazard.
    pub struct HazardKey;
}

settings! {
    /// How hazards behave.
    pub struct Rules {
        /// How many seconds are at least between two new ones, unless one has to be there.
        least_interval: f32 = Game("fHazardMinimumSpawnInterval", 0.1),
        /// The part of the square of its radius within which there is no second one.
        spacing: f32 = Game("fHazardSpacingMult", 0.8),
        /// How many units a foot has. The radius of a hazard is in feet.
        units_per_foot: f32 = Game("fBSUnitsPerFoot", 22.0),
        /// How far one falls at most to the ground.
        longest_fall: f32 = Game("fHazardDropMaxDistance", 1024.0),
        /// How many seconds its model has to stop.
        seconds_to_stop: f32 = Game("fHazardMaxWaitTime", 3.0),
    }
}

bitflags! {
    /// How far a hazard is. The bits are those of the original, which saves have.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct State: u32 {
        /// Its model stops.
        const STOPS = 1;
        /// It is over.
        const IS_OVER = 1 << 1;
        /// One sees it.
        const SHOWN = 1 << 2;
        /// Its end is near: it stops at the end of this frame.
        const ENDS = 1 << 3;
        /// It is shown at the end of this frame.
        const APPEARS = 1 << 4;
    }
}

/// Something that stays at a place and hurts.
#[derive(Clone, Debug, PartialEq)]
pub struct Hazard {
    /// Its record.
    pub record: Link<Record>,
    /// Where it is.
    pub place: Vec3,
    /// How it is turned.
    pub rotation: Mat3,
    /// Who caused it. It harms only their enemies.
    pub owner: Option<ReferenceKey>,
    /// How many seconds it has been there, or how many its model has been stopping.
    pub age: f32,
    /// How many seconds it stays. It stays for good if this is not above 0.
    pub lifetime: f32,
    /// How many seconds ago it looked whom it reaches.
    pub timer: f32,
    /// How far it reaches, in feet.
    pub radius: f32,
    /// How strong its spell is. At 0, the spell says that itself.
    pub magnitude: f32,
    /// How far it is.
    pub state: State,
}

impl Hazard {
    /// One that was put at a place by hand. It stays for good.
    pub fn placed(record: Link<Record>, place: Vec3, rotation: Mat3, forms: &Forms) -> Self {
        Self {
            record,
            place,
            rotation,
            owner: None,
            age: 0.0,
            lifetime: -1.0,
            timer: 0.0,
            radius: forms.get(record).map_or(0.0, |form| form.data.radius),
            magnitude: 0.0,
            state: State::empty(),
        }
    }

    /// What a save says about it. `number` gives the number of a reference.
    pub fn to_save(&self, number: impl FnOnce(ReferenceKey) -> FormId) -> Danger {
        Danger {
            age: self.age,
            lifetime: self.lifetime,
            target_timer: self.timer,
            radius: self.radius,
            magnitude: self.magnitude,
            flags: self.state.bits(),
            hazard: self.record.id,
            owner: self.owner.map_or(FormId(0), number),
        }
    }

    /// Takes over what a save says about it. [`Hazards::resume`] brings back what one sees and hears.
    pub fn restore(&mut self, saved: &Danger, owner: Option<ReferenceKey>) {
        self.age = saved.age;
        self.lifetime = saved.lifetime;
        self.timer = saved.target_timer;
        self.radius = saved.radius;
        self.magnitude = saved.magnitude;
        self.state = State::from_bits_retain(saved.flags);
        self.record = Link::new(saved.hazard);
        self.owner = owner;
    }
}

/// All hazards.
#[derive(Debug, Default)]
pub struct Hazards {
    hazards: SlotMap<HazardKey, Hazard>,
    /// In the order in which they live on.
    order: Vec<HazardKey>,
    /// When the last one began, in seconds since the game did.
    last_spawn: f32,
    /// Those that appear or end, in the order in which they wait for it.
    waiting: Vec<(HazardKey, State)>,
}

impl Hazards {
    /// The hazard with this key, if it is still there.
    pub fn get(&self, key: HazardKey) -> Option<&Hazard> {
        self.hazards.get(key)
    }

    /// The same, to change it.
    pub fn get_mut(&mut self, key: HazardKey) -> Option<&mut Hazard> {
        self.hazards.get_mut(key)
    }

    /// All of them, in the order in which they live on.
    pub fn iter(&self) -> impl Iterator<Item = (HazardKey, &Hazard)> {
        self.order.iter().filter_map(|&key| Some((key, self.hazards.get(key)?)))
    }

    /// Adds one that is there already, such as one that was put there by hand or is in a save.
    pub fn add(&mut self, hazard: Hazard) -> HazardKey {
        let key = self.hazards.insert(hazard);
        self.order.push(key);
        key
    }

    /// Forgets all of them, as before a save is loaded.
    pub fn clear(&mut self) {
        *self = Self { last_spawn: self.last_spawn, ..Self::default() };
    }

    /// Ends one at the end of the frame.
    pub fn end(&mut self, key: HazardKey) {
        let Some(hazard) = self.hazards.get_mut(key) else { return };
        if !hazard.state.contains(State::ENDS) {
            hazard.state |= State::ENDS;
            self.waiting.push((key, State::ENDS));
        }
    }

    /// Lets one be seen and heard again after it came from a save.
    pub fn resume(&self, key: HazardKey, forms: &Forms, mut handle: impl FnMut(HazardKey, Event)) {
        let Some(record) = self.hazards.get(key).and_then(|hazard| forms.get(hazard.record)) else { return };
        let events = [record.data.light.map(Event::Lit), record.data.sound.map(Event::Sounded)];
        events.into_iter().flatten().for_each(|event| handle(key, event));
    }

    /// The model of one has stopped, as its animation says. Otherwise it is over after a [time](Rules).
    pub fn finish(&mut self, key: HazardKey) {
        if let Some(hazard) = self.hazards.get_mut(key) {
            hazard.state |= State::IS_OVER;
        }
    }

    /// Ends one whose cell is reset, if the game made it and it does not stay for good.
    pub fn expire(&mut self, key: HazardKey) {
        if self.hazards.get(key).is_some_and(|hazard| hazard.lifetime >= 0.0) {
            self.end(key);
        }
    }
}

/// What hazards ask about the world.
pub trait Surroundings {
    /// How the model and the cell of a hazard are now.
    fn presence(&mut self, key: HazardKey, hazard: &Hazard) -> Presence;

    /// Whether its model has an animation with which it stops. Asking for it begins it.
    fn stops_slowly(&mut self, key: HazardKey, hazard: &Hazard) -> bool;

    /// The first ground that a line meets.
    fn ground(&self, from: Vec3, to: Vec3) -> Option<Vec3>;

    /// Everybody whom the game thinks about in each frame, and where they stand.
    fn people(&self) -> Vec<(ReferenceKey, Vec3)>;

    /// The player, and where they stand.
    fn player(&self) -> Option<(ReferenceKey, Vec3)>;

    /// Whether somebody and the owner of a hazard are enemies.
    fn is_enemy(&self, who: ReferenceKey, owner: ReferenceKey) -> bool;

    /// Whether the spell of a hazard would do nothing more to somebody: it does not have to go on for its effect, and
    /// works on them already.
    fn is_affected(&self, who: ReferenceKey, spell: Link<Any>) -> bool;
}

/// How much of a hazard is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Presence {
    /// Whether its model is still loading.
    pub is_loading: bool,
    /// Whether it has a model. Without one, nothing happens, as in the original.
    pub has_model: bool,
    /// Whether its cell is loaded.
    pub is_cell_loaded: bool,
    /// Whether its cell is there completely, so that it can hurt.
    pub is_cell_ready: bool,
}

/// What a hazard did, for whoever shows, plays and casts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Its model is there. It is at this place now.
    Appeared(Vec3),
    /// Its light goes on.
    Lit(Link<Any>),
    /// Its light flickers for so many seconds.
    Flickered(f32),
    /// Its light loses so much of its strength. It goes out when nothing is left.
    Faded(f32),
    /// Its sound begins, and goes on.
    Sounded(Link<Any>),
    /// Its sound stops.
    Silenced,
    /// Its spell works on somebody at once.
    Cast(Cast),
    /// It is gone.
    Ended,
}

/// How the spell of a hazard works on somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cast {
    /// The spell.
    pub spell: Link<Any>,
    /// On whom.
    pub who: ReferenceKey,
    /// Who casts it. Otherwise nobody does.
    pub caster: Option<ReferenceKey>,
    /// Which part of its effect it has.
    pub effectiveness: f32,
    /// How strong it is. At 0, the spell says that itself.
    pub magnitude: f32,
}
