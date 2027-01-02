//! Explosions: whom and what they reach, how hard, what they push, and what one sees and hears of them.
//!
//! [`Explosions`] holds all that go on, and lets each do its next step once in each frame:
//!
//! 1. It waits until its model is there. Then it is seen, heard and felt: a flash, a light, sounds, a shaking camera,
//!    and water that splashes.
//! 2. At the moment that the model says, mostly at once, it looks for [what is within its reach](Touched).
//! 3. In the same frame it leaves a mark on the nearest surface, and [hurts](Event) whom no wall protects.
//! 4. One frame later it pushes what can move.
//! 5. It is over when its model and its sounds are.
//!
//! A [chain](Chain) is another kind: it does nothing by itself, but sends a projectile from one person to the next.
//!
//! What is around an explosion comes from [`Surroundings`]. What it does to others goes out as a list of [`Event`]s.

mod appear;
pub mod chain;
mod list;
mod mark;
pub mod push;
mod sight;
mod start;
mod target;

use bitflags::bitflags;
use f4_ai::perks::Place;
use f4_core::{
    formulas::{damage::SkillDamage, explosions::Falloff, hits::Knockdown},
    random::Random,
    settings::{Settings, Source, Value, settings},
};
use f4_forms::{
    Any, Forms, Link,
    equipment::Weapon,
    explosion::{Explosion as Record, Throw},
    impact::ImpactSet,
    physics::MaterialType,
    projectile::Projectile,
    sound::SoundLevel,
};
use f4_physics::BodyKey;
use f4_world::ReferenceKey;
use glam::{Mat3, Vec3};

pub use self::{
    chain::{Carried, Chain, Sending},
    list::{ExplosionKey, Explosions, Fade, FadeStep, Fading, Frame},
    mark::{Mark, Scorch},
    push::{Impulses, Movable, Push, Pushing},
    start::{MagicArea, Spawn, Thrown},
    target::{ReachedLimb, Target},
};
use crate::hit;

/// What a record says about how its explosions behave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Design {
    /// The record.
    pub record: Link<Record>,
    /// See the constants of the [record](Record).
    pub flags: u32,
    /// How hard it pushes.
    pub force: f32,
    /// How much it hurts.
    pub damage: f32,
    /// How far the damage does not get less.
    pub inner_radius: f32,
    /// How far there is damage.
    pub outer_radius: f32,
    /// How far away the whole picture changes. At 0, there is no limit.
    pub image_radius: f32,
    /// How it changes the whole picture.
    pub image_modifier: Option<Link<Any>>,
    /// The enchantment that it puts on those that it hits.
    pub enchantment: Option<Link<Any>>,
    /// Its light.
    pub light: Option<Link<Any>>,
    /// The sounds.
    pub sounds: [Option<Link<Any>>; 2],
    /// How far others hear it.
    pub sound_level: SoundLevel,
    /// What it does to surfaces.
    pub impacts: Option<Link<ImpactSet>>,
    /// An object that it leaves behind.
    pub placed: Option<Link<Any>>,
    /// After how many seconds that object fades.
    pub fade_delay: f32,
    /// What flies out of it.
    pub projectile: Option<Link<Any>>,
    /// Where that flies to.
    pub throw: Throw,
    /// How much those that it hits stagger, from 0 for not at all to 4.
    pub stagger: u32,
}

impl Design {
    /// What the record `link` says.
    pub fn new(link: Link<Record>, record: &Record) -> Self {
        Self {
            record: link,
            flags: record.flags,
            force: record.force,
            damage: record.damage,
            inner_radius: record.inner_radius,
            outer_radius: record.outer_radius,
            image_radius: record.image_radius,
            image_modifier: record.image_modifier,
            enchantment: record.enchantment,
            light: record.light,
            sounds: record.sounds,
            sound_level: record.sound_level,
            impacts: record.impacts,
            placed: record.placed,
            fade_delay: record.fade_delay,
            projectile: record.projectile,
            throw: record.throw,
            stagger: record.stagger,
        }
    }

    /// Whether it has one of the flags that the [record](Record) names.
    pub fn is(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    /// Whom it knocks down.
    pub fn knockdown(&self) -> KnocksDown {
        const PLACE: u32 = 2;
        match (self.flags & Record::KNOCKS_DOWN) >> PLACE {
            1 => KnocksDown::Everybody,
            2 => KnocksDown::ByChance,
            3 => KnocksDown::Others,
            _ => KnocksDown::Nobody,
        }
    }
}

/// Whom an explosion knocks down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnocksDown {
    /// Nobody.
    Nobody,
    /// Everybody.
    Everybody,
    /// Whoever it hurts enough, [by chance](Knockdown).
    ByChance,
    /// Everybody but the player.
    Others,
}

bitflags! {
    /// How far an explosion is, and what is true of it. The bits are those of the original, which saves have.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct State: u32 {
        /// It left its mark.
        const MARKED = 1;
        /// It looked for what it reaches.
        const LOOKED = 1 << 1;
        /// It hurt whom it reaches.
        const HURT = 1 << 2;
        /// It pushed what it reaches.
        const PUSHED = 1 << 3;
        /// It does not fill the whole picture, however near it is.
        const SPARES_IMAGE = 1 << 4;
        /// It is below water.
        const UNDER_WATER = 1 << 5;
        /// One sees it.
        const SHOWN = 1 << 6;
        /// It comes from magic that harms nobody.
        const IS_HARMLESS = 1 << 7;
        /// It looked whether it is below water.
        const KNOWS_WATER = 1 << 8;
        /// It knows how long its sounds are.
        const KNOWS_SOUNDS = 1 << 9;
    }
}

/// The weapon that something came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Origin {
    /// Its record.
    pub weapon: Link<Weapon>,
    /// Which of the stacks of the one who has it. Nothing stands for the weapon without parts.
    pub stack: Option<u32>,
}

/// Something that explodes.
#[derive(Clone, Debug, PartialEq)]
pub struct Explosion {
    /// What its record says.
    pub design: Design,
    /// Where it is.
    pub place: Vec3,
    /// How it is turned.
    pub rotation: Mat3,
    /// Who caused it, if that is known.
    pub owner: Option<Owner>,
    /// What exploded, such as a car, or what was hit by what exploded.
    pub exploded: Option<ReferenceKey>,
    /// The weapon that it came from.
    pub origin: Option<Origin>,
    /// Whether nobody can see it close: it is in no cell, or in one that is far away.
    pub is_distant: bool,
    /// How many seconds it goes on.
    pub age: f32,
    /// How many seconds one sees it.
    pub seen_for: f32,
    /// After how many seconds one does not hear it any more.
    pub heard_until: f32,
    /// After how many seconds it reaches others, as its model says.
    pub reaches_at: f32,
    /// How far the damage does not get less.
    pub inner_radius: f32,
    /// How far there is damage.
    pub outer_radius: f32,
    /// How far away the whole picture changes.
    pub image_radius: f32,
    /// The factor for its damage.
    pub damage_factor: f32,
    /// How much it hurts in its middle, once somebody has asked.
    pub damage: Option<f32>,
    /// How large it is.
    pub scale: f32,
    /// How many frames it has been there, since its model was.
    pub frames: u32,
    /// How far it is.
    pub state: State,
    /// Whether it has a light.
    pub is_lit: bool,
    /// Whether it is over. It goes with the next look at all explosions.
    pub has_ended: bool,
    /// The nearest place on a surface, and the direction away from it. Both are 0 as long as they are not known.
    pub surface: [Vec3; 2],
    /// What it reaches, the nearest first.
    pub touched: Vec<Touched>,
    /// Whom and what it hurts, in the order in which they were found.
    pub targets: Vec<Target>,
    /// What it remembers if it goes on from one person to the next.
    pub chain: Option<Chain>,
}

/// Who caused an explosion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owner {
    /// The reference.
    pub key: ReferenceKey,
    /// Whether it is somebody, and not a trap.
    pub is_person: bool,
    /// Whether it is the player.
    pub is_player: bool,
}

/// A body within the reach of an explosion. Of each body there is only the nearest place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touched {
    /// The nearest place on it.
    pub place: Vec3,
    /// The direction away from its surface.
    pub normal: Vec3,
    /// The body.
    pub body: BodyKey,
    /// Its layer of collision, such as one of [`layer`].
    pub layer: u32,
    /// Whether it only notices what touches it, and stops nothing.
    pub is_trigger: bool,
    /// Whether it moves by itself, and not only as an animation says.
    pub is_movable: bool,
    /// Whether it is the ground of the landscape.
    pub is_ground: bool,
    /// How large the thing is that it belongs to.
    pub size: f32,
    /// What it belongs to.
    pub thing: Thing,
}

/// What a body belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Thing {
    /// Nothing that has a name, such as the ground.
    #[default]
    World,
    /// An object.
    Object(ReferenceKey),
    /// Somebody.
    Person(ReferenceKey),
    /// Something that is there for a moment: another explosion, a projectile, or a hazard.
    Passing(ReferenceKey),
}

impl Thing {
    /// The reference.
    pub fn key(self) -> Option<ReferenceKey> {
        match self {
            Self::World => None,
            Self::Object(key) | Self::Person(key) | Self::Passing(key) => Some(key),
        }
    }
}

/// The layers of collision that explosions know.
pub mod layer {
    /// The parts of somebody's body.
    pub const LIMBS: u32 = 8;
    /// Traps.
    pub const TRAP: u32 = 14;
    /// Things that are held, or lie around as part of a place.
    pub const PROP: u32 = 10;
    /// Large debris.
    pub const LARGE_DEBRIS: u32 = 20;
    /// The shape with which somebody walks.
    pub const WALKER: u32 = 30;
    /// The parts of a dead body.
    pub const DEAD_LIMBS: u32 = 32;
    /// The parts of somebody's body of which the shape that walks knows nothing.
    pub const LOOSE_LIMBS: u32 = 33;
}

settings! {
    /// How explosions behave.
    pub struct ExplosionSettings {
        /// The power from which on one sees nothing but the explosion.
        image_swap_power: f32 = Game("fExplosionImageSpaceSwapPower", 0.6),
        /// How much the camera shakes for each unit of the outer radius.
        shake_per_radius: f32 = Game("fCameraShakeExplosionDistMult", 0.001),
        /// The radius of the explosion for which the splash has the size of its model.
        splash_radius: f32 = Game("fExplosionSplashRadius", 1.0),
        /// The part of the outer radius that must be below water.
        water_part: f32 = Game("fExplosionWaterRadiusRatio", 0.75),
        /// How much an explosion lifts limbs and debris.
        lift: f32 = Game("fExplosionForceClutterUpBias", 0.5),
        /// What something has to be larger than for a mark on it.
        least_marked_size: f32 = Game("fExplosionDecalMinObjectSize", 64.0),
        /// The power from which on somebody can be knocked down.
        least_knockdown_power: f32 = Game("fExplosionForceKnockdownMinimum", 0.15),
        /// How far from the surface an explosion looks whom it can reach.
        sight_distance: f32 = Game("fExplosionLOSBufferDistance", 24.0),
        /// How near walls do not count below a ceiling.
        sight_tolerance: f32 = Game("fExplosionLOSBuffer", 3.0),
        /// How much less a chain does with each person.
        chain_loss: f32 = Game("fMagicChainExplosionEffectivenessDelta", 0.35),
        /// How many units a foot has, for the reach of spells.
        units_per_foot: f32 = Game("fMagicUnitsPerFoot", 22.0),
        /// The time of a frame from which on the game saves the light of explosions.
        longest_frame_with_light: f32 = Ini("fHitEffectThresholdMod:Combat", 0.04),
        /// Whether water reflects explosions.
        is_reflected: bool = Ini("bReflectExplosions:Water", false),
    }
}

/// The settings for explosions.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// How they behave.
    pub explosions: ExplosionSettings,
    /// How they push.
    pub pushing: Pushing,
    /// Whom they knock down.
    pub knockdown: Knockdown,
    /// What a skill for their weapon does.
    pub skills: SkillDamage,
}

impl Settings for Rules {
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        self.explosions.visit(visit);
        self.pushing.visit(visit);
        self.knockdown.visit(visit);
        self.skills.visit(visit);
    }
}

/// What an explosion needs to live through a frame.
pub struct Moment<'a> {
    /// How many seconds pass.
    pub seconds: f32,
    /// The records.
    pub forms: &'a Forms,
    /// The settings.
    pub rules: &'a Rules,
    /// Everything around it.
    pub surroundings: &'a mut dyn Surroundings,
    /// Where chance comes from.
    pub random: &'a mut Random,
    /// What happened, to be added to.
    pub events: &'a mut Vec<Event>,
}

/// What explosions ask about the world.
pub trait Surroundings {
    /// What perks of the player's make of a number: of the [size](PLAYER_SCALE) of their explosions, and of the
    /// [damage](SHOT_IN_VATS) of explosives that they shoot at in V.A.T.S.
    fn ask_player_perks(&mut self, place: Place, number: f32) -> f32;

    /// Whether V.A.T.S. runs, and then the camera.
    fn vats_camera(&self) -> Option<Vec3>;

    /// The player.
    fn player(&self) -> (ReferenceKey, Vec3);

    /// How the model is now. It is asked for in each frame until one sees it.
    fn model(&mut self, explosion: &Explosion) -> Model;

    /// Begins to play one of its sounds, and gives whether that works.
    fn play(&mut self, explosion: &Explosion, sound: Link<Any>) -> bool;

    /// How many seconds its longest sound has, once that is known for all of them.
    fn seconds_of_sounds(&self, explosion: &Explosion) -> Option<f32>;

    /// The sounds of the explosion that one hears below water, which is one of the default objects.
    fn sounds_under_water(&self) -> [Option<Link<Any>>; 2];

    /// How high the water of its cell is.
    fn water_level(&self, place: Vec3) -> Option<f32>;

    /// The places of all objects at a place that are water.
    fn water_objects(&self, place: Vec3) -> Vec<Vec3>;

    /// Every body within a ball around a place, the nearest first.
    fn touch(&mut self, middle: Vec3, radius: f32) -> Vec<Touched>;

    /// The limbs of somebody within that ball that have a condition. Gives their kind, and how far away they are.
    fn touch_limbs(&mut self, who: ReferenceKey, middle: Vec3, radius: f32) -> Vec<ReachedLimb>;

    /// Whether an explosion spares somebody: ghosts, and those whom somebody who explodes cannot hurt.
    fn is_spared(&self, who: ReferenceKey, exploded: Option<ReferenceKey>) -> bool;

    /// Whether something cannot be hurt any more, as it is gone or switched off.
    fn is_gone(&self, who: ReferenceKey) -> bool;

    /// Where something is.
    fn place(&self, who: ReferenceKey) -> Vec3;

    /// The middle of the model of somebody or something, or of the pose of somebody. Nothing if it has none.
    fn middle(&self, who: ReferenceKey) -> Option<Vec3>;

    /// The first thing that a line meets on its way to somebody, apart from who caused the explosion and the weapon of
    /// theirs: which part of the way is before it, and what it belongs to.
    fn first_on_way(
        &self,
        explosion: &Explosion,
        way: [Vec3; 2],
        to: ReferenceKey,
    ) -> Option<(f32, Option<ReferenceKey>)>;

    /// How somebody is who was reached.
    fn person(&self, who: ReferenceKey) -> Person;

    /// Whether an object has health of its own that can be used up.
    fn is_breakable(&self, what: ReferenceKey) -> bool;

    /// Hurts somebody with so much of the full power, and gives how much health that took:
    /// [`Bout::explosion`](hit::Bout::explosion), with the [`blast`](Explosion::blast).
    fn hurt(&mut self, explosion: &Explosion, who: ReferenceKey, blast: &hit::Blast<'static>) -> f32;

    /// The body and mass of something that it pushes. Nothing if that is gone.
    fn movable(&self, body: BodyKey) -> Option<Movable>;

    /// Everything that a line meets, the nearest first.
    fn look(&self, from: Vec3, direction: Vec3, length: f32) -> Vec<Seen>;

    /// How much the skill is that a weapon depends on. Nothing if it depends on none, or nobody has it.
    fn skill(&self, owner: Owner, weapon: Origin) -> Option<f32>;

    /// Everybody within a distance of a place.
    fn people_near(&self, place: Vec3, distance: f32) -> Vec<Candidate>;

    /// Whether no wall is between a place and somebody, as explosions of magic look for it.
    fn is_open(&self, place: Vec3, who: ReferenceKey) -> bool;

    /// Where somebody stands, and how tall they are. Nothing if they are gone.
    fn stands(&self, who: ReferenceKey) -> Option<(Vec3, f32)>;

    /// Where something has to be aimed that flies from a place to somebody: heading and pitch.
    fn aim(&self, projectile: Link<Projectile>, from: Vec3, to: ReferenceKey) -> [f32; 2];
}

/// Where perks change how large the explosions of the player are.
pub const PLAYER_SCALE: Place = Place(100);
/// Where perks change how much explosives do that the player shoots at in V.A.T.S.
pub const SHOT_IN_VATS: Place = Place(144);

/// The model of an explosion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Model {
    /// It has none. Nothing happens then, as in the original.
    None,
    /// It is not loaded yet.
    Loading,
    /// It is there.
    Ready {
        /// How far from its middle the model says that it reaches.
        blast_radius: Option<f32>,
        /// How many seconds its animation takes.
        seconds: Option<f32>,
        /// After how many seconds it reaches others.
        reaches_at: f32,
    },
}

/// How somebody is whom an explosion reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Person {
    /// Whether they are dead, or will be.
    pub is_dead: bool,
    /// Whether they cannot be knocked down.
    pub stands_firm: bool,
    /// Their health now.
    pub health: f32,
    /// Their health without wounds and effects.
    pub full_health: f32,
    /// Whether they turn into a puddle, so that nothing pushes them.
    pub is_melting: bool,
}

/// Somebody near the last one in a chain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    /// Who.
    pub key: ReferenceKey,
    /// Where they stand.
    pub place: Vec3,
    /// How tall they are.
    pub height: f32,
    /// Whether nothing can come of it, as they have no model, are a ghost or are dead.
    pub is_out: bool,
    /// Whether they are with the player.
    pub is_with_player: bool,
    /// Whether the owner of the chain may attack them.
    pub is_enemy: bool,
}

/// Something that a line meets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// The body.
    pub body: BodyKey,
    /// The direction away from its surface. It can be undefined.
    pub normal: Vec3,
    /// Whether it was met from the inside.
    pub is_inside: bool,
    /// Whether it belongs to somebody.
    pub is_person: bool,
    /// What it is made of.
    pub material: Option<Link<MaterialType>>,
}

/// What an explosion did, for whoever shows, plays, moves and hurts.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// It leaves an object behind. If the record is a list, one of its objects is chosen.
    Placed {
        /// The record of the object.
        object: Link<Any>,
        /// After how many seconds it fades. Otherwise it stays as long as others that the game made.
        fades_after: Option<f32>,
        /// Whether it stays for good.
        is_permanent: bool,
    },
    /// It is so near that one sees nothing else. The effect for that is one of the default objects.
    FilledImage,
    /// Its model is there, as large as this.
    Appeared {
        /// The factor for its size.
        scale: f32,
        /// Whether one does not see it, as it fills the whole picture.
        is_hidden: bool,
    },
    /// Its light goes on.
    Lit(Link<Any>),
    /// Its light has this part of its full strength now.
    Dimmed(f32),
    /// Others may notice it. Whoever caused it is to blame.
    Noticed,
    /// The camera shakes with this strength.
    Shook(f32),
    /// Water splashes.
    Splashed {
        /// Where the surface is.
        place: Vec3,
        /// How large the splash is.
        scale: f32,
        /// How it is turned around its axis.
        angle: f32,
    },
    /// Splinters fly around it, see [`debris`](crate::debris).
    ThrewDebris {
        /// How much it lifts them.
        lift: f32,
    },
    /// Water reflects it.
    Reflected,
    /// It leaves a mark.
    Marked(Mark),
    /// The whole picture changes, as the player is near enough.
    ChangedImage {
        /// How.
        modifier: Link<Any>,
        /// How much, from 0 to 1.
        strength: f32,
    },
    /// Scripts and the thing itself hear that it was hit.
    Hit(ReferenceKey),
    /// The enchantment works on somebody.
    Enchanted {
        /// Who.
        who: ReferenceKey,
        /// The enchantment.
        magic: Link<Any>,
    },
    /// Somebody falls down, away from it.
    KnockedDown(ReferenceKey),
    /// An object is damaged.
    Damaged {
        /// Which.
        what: ReferenceKey,
        /// How much.
        damage: f32,
    },
    /// A body of an object that breaks piece by piece is damaged.
    DamagedPiece {
        /// The object.
        what: ReferenceKey,
        /// The body.
        body: BodyKey,
        /// How much.
        damage: f32,
    },
    /// It pushes something.
    Pushed(Push),
    /// A chain sends something to the next person.
    Sent(chain::Sending),
    /// It is over.
    Ended,
}

impl Explosion {
    /// How much is left of its power at a distance.
    pub fn power(&self, distance: f32) -> f32 {
        Falloff { inner_radius: self.inner_radius, outer_radius: self.outer_radius }.power(distance)
    }

    /// How much it hurts in its middle. This is worked out once.
    pub fn damage(&mut self, moment: &Moment<'_>) -> f32 {
        if let Some(damage) = self.damage.filter(|&damage| damage >= 0.0) {
            return damage;
        }
        let owner = self.owner.filter(|owner| owner.is_person);
        let skill = owner.zip(self.origin).and_then(|(owner, origin)| {
            let skill = moment.surroundings.skill(owner, origin)?;
            Some(moment.rules.skills.factor(skill, owner.is_player))
        });
        let damage = self.design.damage * self.damage_factor * skill.unwrap_or(1.0);
        self.damage = Some(damage);
        damage
    }

    /// What it does to somebody whom so much of its power reaches, for [`Bout::explosion`](hit::Bout::explosion). Who
    /// has the world fills in the weapon and the reference.
    pub fn blast(&self, damage: f32, power: f32) -> hit::Blast<'static> {
        hit::Blast {
            source: None,
            weapon: None,
            damage,
            power,
            stagger: self.design.stagger,
            is_nobodys: self.state.contains(State::IS_HARMLESS),
        }
    }

    /// Lets it go on for `moment.seconds`.
    pub fn update(&mut self, moment: &mut Moment<'_>) {
        if self.chain.is_some() {
            self.go_on(moment);
            return;
        }
        if !self.appear(moment) {
            return;
        }
        if self.age >= self.reaches_at && !self.state.contains(State::LOOKED) {
            self.find_targets(moment);
        }
        self.frames = self.frames.wrapping_add(1);
        if self.is_lit {
            let part = 1.0 - self.age * 2.0 / self.seen_for;
            moment.events.push(Event::Dimmed(if part >= 0.0 { part } else { 0.0 }));
        }
        if !self.state.contains(State::KNOWS_SOUNDS)
            && let Some(seconds) = moment.surroundings.seconds_of_sounds(self)
        {
            self.state |= State::KNOWS_SOUNDS;
            self.heard_until = seconds + self.age;
        }
        let until = if self.seen_for > self.heard_until { self.seen_for } else { self.heard_until };
        if self.age > until {
            self.end(moment.events);
        } else {
            self.reach(moment);
        }
        self.age += moment.seconds;
    }

    /// Leaves a mark, hurts and pushes, each when it is time.
    fn reach(&mut self, moment: &mut Moment<'_>) {
        if self.frames > 0 && self.state.contains(State::HURT) && !self.state.contains(State::PUSHED) {
            self.push(moment);
        }
        if self.state.contains(State::LOOKED) && !self.state.contains(State::MARKED) {
            self.state |= State::MARKED;
            self.mark(moment);
            if !self.state.contains(State::HURT) {
                self.hurt(moment);
            }
        }
    }

    /// Ends it.
    fn end(&mut self, events: &mut Vec<Event>) {
        if !self.has_ended {
            self.has_ended = true;
            events.push(Event::Ended);
        }
    }
}
