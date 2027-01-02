//! Things that fly: bullets, arrows, grenades, missiles, flames, beams and mines, from the moment when they leave
//! the weapon until they are gone.
//!
//! [`Projectiles`] holds all that are in the air, and moves them once in each frame. What is in the way, where
//! targets are and who walks over a mine comes from [`Surroundings`]. What a projectile does to others goes out as
//! a list of [`Event`]s: whoever deals damage, lets things explode, shows sparks or plays sounds reads them.
//!
//! The six kinds differ in how they find what they hit:
//!
//! | Kind | Finds it by |
//! |---|---|
//! | [Missiles](Kind::Missile), such as bullets, and [arrows](Kind::Arrow) | moving their shape along each frame's way |
//! | [Grenades](Kind::Grenade) and mines | falling and rolling in physics, which reports what they touch |
//! | [Beams](Kind::Beam) | one line to the end of their range |
//! | [Flames](Kind::Flames) | four lines within a cone, again in each frame |
//! | [Cones](Kind::Cone) | moving a ball that grows on its way |
//! | [Barriers](Kind::Barrier) | standing there |

pub mod barrier;
pub mod beam;
mod cone;
pub mod contact;
pub mod flash;
pub mod flight;
pub mod fuse;
pub mod launch;
mod line;
mod list;
pub mod saved;
pub mod stuck;
pub mod thrown;

use bitflags::bitflags;
use f4_core::{
    formulas::{archery::Bow, explosions::GrenadeFuse},
    maths::Transform,
    random::Random,
    settings::{Settings, Source, Value},
};
use f4_forms::{FormId, Forms, Link, explosion::Explosion, projectile::Projectile as Record};
use f4_world::ReferenceKey;
use glam::Vec3;

pub use self::{
    barrier::Barriers,
    beam::Drawn,
    cone::Cones,
    contact::{Contact, Impact, OnHit, Person, Struck},
    flight::{Flight, Wobble},
    fuse::{Blast, Mines, Passerby},
    launch::{Shooter, Shot, SpellCarried, Surface, Tracer, next_tracer, power_of_charge},
    list::{Limits, ProjectileKey, Projectiles},
    saved::{Known, Stance},
    stuck::{FiredWith, LeftBehind, Pinned, Pins},
    thrown::{Grenades, Throw},
};

/// What a record says about how its projectiles behave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Design {
    /// The record.
    pub record: Link<Record>,
    /// See the constants of the [record](Record).
    pub flags: u32,
    /// The factor for how fast it falls.
    pub gravity: f32,
    /// How many units it flies in a second.
    pub speed: f32,
    /// How many units it flies at most.
    pub range: f32,
    /// How near somebody must come for it to explode.
    pub explosion_distance: f32,
    /// After how many seconds it explodes.
    pub explosion_time: f32,
    /// How it explodes.
    pub explosion: Option<Charge>,
    /// How wide a cone opens, in degrees.
    pub spread: f32,
    /// How thick it is.
    pub radius: f32,
    /// How hard it pushes.
    pub force: f32,
    /// How many seconds it is there.
    pub lifetime: f32,
    /// Within how many seconds it fades at the end of that time. 0 if it does not.
    pub fade_time: f32,
    /// Each how many shots one leaves a trace. 0 means never.
    pub tracer_interval: u8,
}

/// An explosion that waits to happen: what a projectile has to know about it before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Charge {
    /// The explosion.
    pub explosion: Link<Explosion>,
    /// Whether it goes on from one target to the next.
    pub is_chain: bool,
    /// Whether something else flies out of it.
    pub throws: bool,
    /// Whether it hurts.
    pub hurts: bool,
}

impl Design {
    /// What the record `link` says.
    pub fn new(link: Link<Record>, record: &Record, forms: &Forms) -> Self {
        let charge = |link| {
            let explosion = &forms.get(link)?.data;
            Some(Charge {
                explosion: link,
                is_chain: explosion.flags & Explosion::CHAIN != 0,
                throws: explosion.projectile.is_some(),
                hurts: explosion.damage > 0.0,
            })
        };
        Self {
            record: link,
            flags: record.flags,
            gravity: record.gravity,
            speed: record.speed,
            range: record.range,
            explosion_distance: record.explosion_distance,
            explosion_time: record.explosion_time,
            explosion: record.explosion.and_then(charge),
            spread: record.spread,
            radius: record.radius,
            force: record.force,
            lifetime: record.lifetime,
            fade_time: record.fade_time,
            tracer_interval: record.tracer_interval,
        }
    }

    /// Whether it has one of the flags that the [record](Record) names.
    pub fn is(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    /// Whether thrown ones lie and wait until somebody comes near.
    pub fn is_mine(&self) -> bool {
        self.is(Record::HAS_OTHER_TRIGGER) && self.explosion_distance > 0.0
    }
}

/// Whom or what something is meant for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// The reference.
    pub key: ReferenceKey,
    /// Whether it is somebody.
    pub is_person: bool,
    /// The number of the limb that it should hit.
    pub limb: Option<u32>,
}

bitflags! {
    /// What is true of a projectile at the moment.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct State: u64 {
        /// It leaves a trace that one sees.
        const TRACER = 1;
        /// It finds what it hits with a line, and not by moving.
        const IS_LINE = 1 << 1;
        /// It moves with what it sticks to.
        const FOLLOWS = 1 << 2;
        /// Somebody disarmed it.
        const IS_OFF = 1 << 3;
        /// Somebody put it into the pocket of its target.
        const PLANTED = 1 << 4;
        /// The one who has it in their pocket knows.
        const NOTICED = 1 << 5;
        /// It counts as a hit on its target, whatever it hits.
        const ALWAYS_HITS = 1 << 6;
        /// It explodes in front of what it hit, and not where it is.
        const EXPLODES_AT_HIT = 1 << 7;
        /// A perk of the player's kept this mine from noticing them.
        const SPARES_PLAYER = 1 << 8;
        /// It is gone once it explodes.
        const ENDS_WITH_EXPLOSION = 1 << 9;
        /// All of its hits were handled.
        const SETTLED = 1 << 10;
        /// What it hits shows no marks.
        const IS_SILENT = 1 << 11;
        /// It does not move any more, and is taken away once its hits were handled.
        const ENDED = 1 << 12;
        /// Its caster used both hands.
        const DUAL_CAST = 1 << 13;
        /// It starts where the shot says, and not at the weapon.
        const HAS_OWN_ORIGIN = 1 << 14;
        /// It explodes now, whatever its timer says.
        const EXPLODES_NOW = 1 << 15;
        /// It hurts nobody who is not fighting.
        const SPARES_PEACEFUL = 1 << 16;
        /// It should go past its target.
        const MISSES_ON_PURPOSE = 1 << 17;
        /// It hits no people but its target.
        const ONLY_TARGET = 1 << 18;
        /// Somebody threw it back with a perk.
        const RICOCHETED = 1 << 19;
        /// It goes through up to three things.
        const PENETRATES = 1 << 20;
        /// The flames of this shot burn on, so that what they hit counts anew.
        const IS_FED = 1 << 21;
        /// It touched water.
        const WAS_IN_WATER = 1 << 22;
        /// It flies past what is close to the shooter and not its target.
        const IGNORES_NEAR = 1 << 23;
        /// The shooter aimed with help.
        const AUTO_AIMED = 1 << 24;
        /// It hides its trail of smoke until it has flown some way.
        const HIDES_TRAIL = 1 << 25;
        /// It hit a shield.
        const HIT_SHIELD = 1 << 26;
        /// Its next moment shows whether it pins a limb.
        const WILL_IMPALE = 1 << 27;
        /// A perk of its shooter's keeps it from getting weaker with what it goes through.
        const KEEPS_POWER = 1 << 28;
        /// It has no model that one sees, such as beams without a trace and what is in a pocket.
        const HAS_NO_MODEL = 1 << 29;
        /// Physics moves it.
        const IS_MOVED_BY_PHYSICS = 1 << 30;
        /// It was fired in a fight, by somebody else than the player.
        const FIRED_IN_FIGHT = 1 << 31;
        /// It hit its target, or the camera of V.A.T.S. that follows it saw it come near.
        const REACHED_TARGET = 1 << 32;
        /// It has moved by itself.
        const HAS_MOVED = 1 << 33;
        /// Its sound has stopped.
        const IS_QUIET = 1 << 35;
        /// It comes from a save, and its model is not there yet. Nothing happens to it until it
        /// [starts again](Projectile::resume).
        const WAITS_FOR_MODEL = 1 << 36;
        /// Another projectile hit it. Whoever handles that [hit](Event::Hit) says so.
        const WAS_HIT = 1 << 34;
    }
}

/// How a projectile finds what it hits, with what only this kind has to remember.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// It flies straight on, falls or follows its target.
    Missile(OnHit),
    /// A missile from a bow, or anything that can stick in a wall like one.
    Arrow(OnHit),
    /// It was thrown, and physics moves it.
    Grenade {
        /// Whether it can hit the one who threw it by now.
        hits_thrower: bool,
    },
    /// A line that is there at once.
    Beam(Beam),
    /// Flames from a weapon that fires on and on.
    Flames(Flames),
    /// Something that gets wider, such as a shout.
    Cone(Cone),
    /// A wall.
    Barrier {
        /// How wide it is.
        width: f32,
    },
}

/// What a beam remembers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Beam {
    /// Where its model is, once it has one.
    pub drawn: Option<Drawn>,
    /// The line whose answer comes in the next frame: its two ends.
    pub asked: Option<[Vec3; 2]>,
    /// Whether it lies where it should.
    pub is_placed: bool,
    /// Whether it has hurt somebody since it was last fired.
    pub has_hurt: bool,
    /// The power that it has in each frame after the first.
    pub first_power: f32,
}

/// What flames remember.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flames {
    /// How far they spread to each side, in radians. It comes from the model, as
    /// [`angle_of_model`](Self::angle_of_model) says.
    pub angle: f32,
    /// Seconds since the weapon last fed them.
    pub unfed: f32,
}

impl Flames {
    /// How far flames spread whose particles leave within `declination` of their direction.
    pub fn angle_of_model(declination: f32) -> f32 {
        const PART_THAT_HITS: f32 = 0.9;
        const WITHOUT_PARTICLES: f32 = 0.05;
        let angle = declination * PART_THAT_HITS;
        if angle == 0.0 { WITHOUT_PARTICLES } else { angle }
    }
}

impl Default for Flames {
    fn default() -> Self {
        Self { angle: Self::angle_of_model(0.0), unfed: 0.0 }
    }
}

/// What a cone remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cone {
    /// Where it began.
    pub origin: Vec3,
    /// How much wider it gets with each unit that it flies.
    pub widening: f32,
    /// How wide it is at the start.
    pub first_radius: f32,
    /// How wide it is now.
    pub radius: f32,
    /// The parts of objects that it has met. It does nothing more to them.
    pub met: Vec<(Option<f4_physics::BodyKey>, Option<ReferenceKey>)>,
    /// Seconds since it last raised dust or water.
    pub since_dust: f32,
}

/// Something that flies.
#[derive(Clone, Debug, PartialEq)]
pub struct Projectile {
    /// What its record says.
    pub design: Design,
    /// How it finds what it hits.
    pub kind: Kind,
    /// Who or what fired it.
    pub shooter: Option<ReferenceKey>,
    /// Whether that is somebody, and not a trap.
    pub is_from_person: bool,
    /// Where the shooter stood, if what is between there and the weapon is hit as well.
    pub fired_from: Option<Vec3>,
    /// Which hand or voice its spell came from.
    pub casting_source: Option<u32>,
    /// Whether it was in the world from the start, and does not get too old.
    pub is_placed: bool,
    /// Whom or what it is meant for.
    pub target: Option<Target>,
    /// Where it is. In the frame of a hit, that is where it hit.
    pub position: Vec3,
    /// Where its next step begins. Unlike its position, this does not go back to a hit that it goes through.
    pub reached: Vec3,
    /// The direction that it points in: the heading of a compass, in radians.
    pub heading: f32,
    /// How far it points down, in radians. Up is negative.
    pub pitch: f32,
    /// How many units it flies in a second along each axis.
    pub velocity: Vec3,
    /// The direction of its last step.
    pub direction: Vec3,
    /// How far a line went that hit something. Saves have it as the length of the direction, which is 1 for all others.
    pub reach: f32,
    /// How long its last step was.
    pub step: f32,
    /// How far it has flown.
    pub distance: f32,
    /// How far it can fly. Once a line has hit something, how far away that is.
    pub range: f32,
    /// How many seconds it has been there.
    pub age: f32,
    /// How strong it is: 1 for a whole shot, and less for one of several pellets or a weapon that was not charged.
    pub power: f32,
    /// How many times as fast as its record says it is.
    pub speed_factor: f32,
    /// How many times as fast as others it is for the weapon that it comes from.
    pub weapon_factor: f32,
    /// How large it is, and its explosion.
    pub scale: f32,
    /// How much it hurts at full power.
    pub damage: f32,
    /// Whether it carries a spell.
    pub is_spell: bool,
    /// How it explodes.
    pub charge: Option<Charge>,
    /// The seconds until it explodes. Without it, nothing has started the timer.
    pub timer: Option<f32>,
    /// The seconds until its lamp blinks again.
    pub blink: f32,
    /// How much one can still see of it and how bright its light is, from 0 to 1.
    pub opacity: f32,
    /// What it has hit.
    pub impacts: Vec<Impact>,
    /// Where it is in what it sticks in, if that can move.
    ///
    /// For beams and flames, it is how the model is turned when the weapon points to the north. For beams of somebody that
    /// stay on, it takes places in the world to where the shooter saw them when the beam last looked for what it hits.
    pub hold: Transform,
    /// How the limb lies that it has pinned.
    pub pinned: Pinned,
    /// What was shot, if that is a thing that one can pick up again, such as junk.
    pub cargo: Option<ReferenceKey>,
    /// What it was fired with.
    pub fired_with: FiredWith,
    /// What is true of it now.
    pub state: State,
}

impl Projectile {
    /// The factor of gravity, for which 1 is that of everything else.
    fn gravity(&self, flight: &Flight) -> f32 {
        let gravity = if self.design.is(Record::GRENADE) { 1.0 } else { self.design.gravity };
        match self.kind {
            Kind::Arrow(_) => flight.weak_arrow_gravity - (flight.weak_arrow_gravity - gravity) * self.power,
            _ => gravity,
        }
    }

    /// How many units it flies in a second as long as nothing changes that.
    pub fn speed(&self) -> f32 {
        self.weapon_factor * self.design.speed * self.speed_factor
    }

    /// Flies on in the direction that it points in.
    pub fn reset_velocity(&mut self) {
        let speed = self.speed();
        let level = (-self.pitch).cos() * speed;
        self.velocity = Vec3::new(self.heading.sin() * level, self.heading.cos() * level, (-self.pitch).sin() * speed);
    }

    /// Points up or down. Nothing flies within a degree of straight up or down.
    fn set_pitch(&mut self, pitch: f32) {
        let steepest = 1.0_f32.to_radians() * 89.0;
        self.pitch = if pitch < -steepest {
            -steepest
        } else if pitch <= steepest {
            pitch
        } else {
            steepest
        };
    }

    /// Lets it stop, and has it taken away once its hits are handled.
    pub fn end(&mut self, events: &mut Vec<Event>) {
        if !self.state.contains(State::ENDED) {
            self.state |= State::ENDED;
            events.push(Event::Ended);
        }
    }

    /// Whether nothing more will come of it.
    pub fn is_finished(&self) -> bool {
        self.state.contains(State::ENDED) && (self.impacts.is_empty() || self.state.contains(State::SETTLED))
    }

    /// Whether it has flown as far as it can, unless it waits for its hits to be handled.
    fn is_past_range(&self) -> bool {
        !self.has_range_left() && (self.impacts.is_empty() || self.state.contains(State::SETTLED))
    }

    /// Whether it can still fly on. What is nowhere, as its numbers went wrong, cannot.
    fn has_range_left(&self) -> bool {
        self.range >= self.distance
    }

    /// Forgets what it hit, as flames do that burn on.
    fn forget_impacts(&mut self) {
        self.impacts.clear();
        self.state -= State::SETTLED | State::IS_FED;
    }

    /// Lets `moment.seconds` pass.
    pub fn update(&mut self, moment: &mut Moment<'_>) {
        if self.state.contains(State::IS_FED) {
            self.forget_impacts();
        }
        if !self.state.intersects(State::ENDED | State::WAITS_FOR_MODEL) {
            self.fade();
            match self.kind {
                Kind::Missile(_) | Kind::Arrow(_) => self.fly(moment),
                Kind::Grenade { .. } => self.roll(moment),
                Kind::Beam(_) => self.shine(moment),
                Kind::Flames(_) => self.burn(moment),
                Kind::Cone(_) => self.widen(moment),
                Kind::Barrier { .. } => self.stand(moment),
            }
            self.age += moment.seconds;
        }
        self.handle_impacts(moment);
        if let Kind::Arrow(_) = self.kind
            && self.state.contains(State::SETTLED)
            && !self.state.contains(State::IS_QUIET)
        {
            self.state |= State::IS_QUIET;
            moment.events.push(Event::Silenced);
        }
    }

    /// Lets beams and cones that are there at once fade at the end of their time.
    fn fade(&mut self) {
        let fades = match self.kind {
            Kind::Beam(_) => !self.design.is(Record::IS_UPDATED_ALWAYS),
            Kind::Cone(_) => self.design.is(Record::HITS_AT_ONCE),
            Kind::Missile(_) | Kind::Arrow(_) | Kind::Grenade { .. } | Kind::Flames(_) | Kind::Barrier { .. } => false,
        };
        if fades && self.design.fade_time > 0.0 {
            self.opacity = ((self.design.lifetime - self.age) / self.design.fade_time).clamp(0.0, 1.0);
        }
    }

    /// Lets a barrier stand there until its time is up.
    fn stand(&mut self, moment: &mut Moment<'_>) {
        if self.age >= self.design.lifetime {
            self.end(moment.events);
        }
    }
}

/// A spin around any axis, at most 1 around each of the three.
pub(crate) fn any_spin(random: &mut Random) -> Vec3 {
    // The last one is chosen first.
    let [z, y, x] = [(); 3].map(|()| random.between(-1.0, 1.0));
    Vec3 { x, y, z }
}

/// The settings for everything that flies.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// Missiles, arrows and lines.
    pub flight: Flight,
    /// How arrows wobble in what they hit.
    pub wobble: Wobble,
    /// Arrows that leave a bow.
    pub bow: Bow,
    /// Grenades and mines that were thrown.
    pub grenades: Grenades,
    /// How soon a grenade explodes that hit something.
    pub grenade_fuse: GrenadeFuse,
    /// How mines notice somebody and warn them.
    pub mines: Mines,
    /// Cones.
    pub cones: Cones,
    /// Limbs that are pinned to walls.
    pub pins: Pins,
    /// Walls that spells make.
    pub barriers: Barriers,
    /// Hits that are thrown back.
    pub ricochets: contact::Ricochets,
    /// How many there can be.
    pub limits: Limits,
}

impl Settings for Rules {
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        self.flight.visit(visit);
        self.wobble.visit(visit);
        self.bow.visit(visit);
        self.grenades.visit(visit);
        self.grenade_fuse.visit(visit);
        self.mines.visit(visit);
        self.cones.visit(visit);
        self.pins.visit(visit);
        self.barriers.visit(visit);
        self.ricochets.visit(visit);
        self.limits.visit(visit);
    }
}

/// What a projectile needs to live through a part of a frame.
pub struct Moment<'a> {
    /// How many seconds pass.
    pub seconds: f32,
    /// The settings.
    pub rules: &'a Rules,
    /// Everything around it.
    pub surroundings: &'a dyn Surroundings,
    /// Where chance comes from.
    pub random: &'a mut Random,
    /// What happened, to be added to.
    pub events: &'a mut Vec<Event>,
}

/// What projectiles ask about the world.
///
/// Whoever implements it asks [physics](f4_physics::Physics) and knows what each body belongs to. The layer and the
/// shape of a projectile follow from its [`Design`], and nothing of its shooter is in its way.
pub trait Surroundings {
    /// Adds everything that the projectile meets on its way from one place to another to `contacts`, the nearest
    /// first. It has the form of its model, or is a ball.
    fn sweep(&self, projectile: &Projectile, way: [Vec3; 2], contacts: &mut Vec<Contact>);

    /// Adds everything that a line meets to `contacts`, the nearest first, with the parts of people instead of the
    /// shape that they walk with.
    fn line(&self, projectile: &Projectile, way: [Vec3; 2], contacts: &mut Vec<Contact>);

    /// Where a projectile should hit its target: the limb that it is meant for, else the chest, else what the shooter
    /// sees of it. Nothing if the target is gone.
    fn aim_point(&self, projectile: &Projectile) -> Option<Vec3>;

    /// Where the weapon is that fires a beam or flames, and where it points. Nothing if it is gone.
    fn muzzle(&self, projectile: &Projectile) -> Option<Muzzle>;

    /// The part of the world that is loaded, as its lowest and highest corner. Without one, there is no end.
    fn loaded_area(&self) -> Option<[Vec3; 2]>;

    /// Calls `meet` for everybody near enough to be looked at closely, the player last, until it says that it has
    /// found somebody.
    fn passersby(&self, mine: &Projectile, meet: &mut dyn FnMut(&Passerby) -> bool);

    /// Whether nothing but `besides` and the shooter is between two places.
    fn is_clear(&self, projectile: &Projectile, way: [Vec3; 2], besides: Option<ReferenceKey>) -> bool;

    /// Where something stands, its middle above that, and its top.
    fn heights(&self, reference: ReferenceKey) -> Option<[Vec3; 3]>;

    /// Where somebody stands and looks who fires a beam that stays on. Without an answer, such a beam goes straight on
    /// from the weapon.
    fn stance(&self, _shooter: ReferenceKey) -> Option<Stance> {
        None
    }

    /// How high the water is at a place.
    fn water_level(&self, place: Vec3) -> Option<f32>;

    /// Whether the limb came off that was hit.
    fn is_limb_off(&self, impact: &Impact) -> bool;

    /// Where the thing is now that was hit. Nothing if it is gone or broken.
    fn holder(&self, impact: &Impact) -> Option<Transform>;

    /// Whether it is not in a room.
    fn is_outside(&self) -> bool;

    /// The first thing below a place, at most `depth` units down, that raises dust.
    fn ground(&self, projectile: &Projectile, place: Vec3, depth: f32) -> Option<Contact>;
}

/// Where a weapon is now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Muzzle {
    /// Where shots leave it.
    pub position: Vec3,
    /// Where it points to: the heading of a compass, in radians.
    pub heading: f32,
    /// How far down it points, in radians.
    pub pitch: f32,
}

/// What a projectile did, for whoever deals damage, shows effects, plays sounds or moves bodies.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// It hit something, and now that counts.
    Hit(Hit),
    /// It went through a place that only notices it, such as one that springs a trap.
    Triggered(ReferenceKey),
    /// It touched water.
    Splashed {
        /// Where.
        place: Vec3,
        /// How large the splash is.
        size: f32,
    },
    /// A line went by. The player hears that if they are near, did not fire it and were not hit.
    PassedBy {
        /// Where it began and ended.
        way: [Vec3; 2],
    },
    /// It explodes.
    Exploded(Blast),
    /// Its lamp goes on or off, with its sound.
    Blinked,
    /// The one who has it in their pocket finds out.
    Noticed(ReferenceKey),
    /// It starts, and is a danger that others notice from now on.
    Started(Start),
    /// It makes the sound of its record from now on, which goes along with it.
    Sounded,
    /// The sound that it makes while it flies stops, as it hit something.
    Silenced,
    /// It put down what was shot with it.
    Left(LeftBehind),
    /// It lies still, and physics does not move it any more.
    Fixed,
    /// It fell off what it hit, and lies around from now on.
    Dropped(Throw),
    /// It was thrown, or hit something while it was.
    Thrown(Throw),
    /// It loses speed and spin faster or slower from now on. Nothing means that it stays as it was.
    Damped {
        /// Which part of its speed it loses each second.
        linear: Option<f32>,
        /// Which part of its spin it loses each second.
        angular: Option<f32>,
    },
    /// What fell was given a collision group of its own, so that it can hit the one who threw it.
    HitsThrower,
    /// It goes into what it hit and stays there.
    Stuck {
        /// What it hit.
        impact: Impact,
        /// Where its model is now. For people, it goes on as a part of theirs.
        place: Vec3,
    },
    /// It pins the limb that it tore off, and takes it along to the next wall.
    Impales(Impact),
    /// The smoke behind it shows.
    ShowedTrail,
    /// It raises dust from the ground below.
    RaisedDust(Contact),
    /// It raises water.
    Sprayed {
        /// Where.
        place: Vec3,
        /// How much.
        size: f32,
    },
    /// How long flames look, from 0 to 1.
    Stretched(f32),
    /// It pushes something without hitting it.
    Pushed(Push),
    /// Its spell reaches something.
    Cast {
        /// What it reaches, and where.
        at: Contact,
        /// Whether that leaves marks and sounds, as a hit does.
        shows: bool,
    },
    /// The poison on it gets into somebody.
    Poisoned {
        /// Who.
        who: ReferenceKey,
        /// The poison.
        poison: FormId,
        /// Whether that is all that it does to them, so that they have to be told that somebody attacks them.
        is_only_harm: bool,
    },
    /// It stops, and will be taken away.
    Ended,
}

/// What one sees of a projectile when it starts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Start {
    /// Whether the weapon flashes, if its record has a model for that. The weapon of somebody who is dead or
    /// unconscious does not.
    pub flashes: bool,
    /// Whether its model is there, and its light if the record has one.
    pub is_shown: bool,
}

/// How a cone pushes something that can move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    /// What.
    pub body: Option<f4_physics::BodyKey>,
    /// How hard, before what it is made of and its mass change that.
    pub force: f32,
    /// Which way.
    pub direction: Vec3,
    /// How it makes it spin, for the same force.
    pub spin: Vec3,
}

/// What came of a hit.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// What was hit, and where.
    pub impact: Impact,
    /// Whether the weapon or spell does something to what was hit.
    pub hurts: bool,
    /// Whether the hit leaves marks and sounds.
    pub shows: bool,
    /// The direction in which what was hit is pushed.
    pub push: Option<Vec3>,
    /// How far it flew, for weapons that get weaker with the distance.
    pub distance: f32,
}

#[cfg(test)]
mod tests {
    use f4_core::{maths::Transform, random::Random};
    use f4_forms::{FormId, Forms, Link, projectile::Projectile as Record};
    use f4_world::ReferenceKey;
    use glam::Vec3;

    use super::{
        Contact, Design, Event, Impact, Moment, Muzzle, Passerby, Projectile, Projectiles, Rules, Shot, Start, Struck,
        Surroundings, Throw, flight::GRAVITY,
    };

    /// Nothing but perhaps a wall, which whatever flies north meets here.
    struct Wall(Option<f32>);

    impl Surroundings for Wall {
        fn sweep(&self, _: &Projectile, [from, to]: [Vec3; 2], contacts: &mut Vec<Contact>) {
            contacts.extend(self.0.filter(|&wall| from.y < wall && to.y >= wall).map(|wall| {
                let part_of_way = (wall - from.y) / (to.y - from.y);
                Contact {
                    point: from + (to - from) * part_of_way,
                    normal: Vec3::NEG_Y,
                    part_of_way,
                    layer: 1,
                    body: None,
                    piece: 0,
                    is_inside: false,
                    is_trigger: false,
                    is_movable: false,
                    material: None,
                    struck: Struck::World,
                }
            }));
        }

        fn line(&self, projectile: &Projectile, way: [Vec3; 2], contacts: &mut Vec<Contact>) {
            self.sweep(projectile, way, contacts);
        }

        fn aim_point(&self, _: &Projectile) -> Option<Vec3> {
            None
        }

        fn muzzle(&self, _: &Projectile) -> Option<Muzzle> {
            None
        }

        fn loaded_area(&self) -> Option<[Vec3; 2]> {
            None
        }

        fn passersby(&self, _: &Projectile, _: &mut dyn FnMut(&Passerby) -> bool) {}

        fn is_clear(&self, _: &Projectile, _: [Vec3; 2], _: Option<ReferenceKey>) -> bool {
            true
        }

        fn heights(&self, _: ReferenceKey) -> Option<[Vec3; 3]> {
            None
        }

        fn water_level(&self, _: Vec3) -> Option<f32> {
            None
        }

        fn is_limb_off(&self, _: &Impact) -> bool {
            false
        }

        fn holder(&self, _: &Impact) -> Option<Transform> {
            None
        }

        fn is_outside(&self) -> bool {
            true
        }

        fn ground(&self, _: &Projectile, _: Vec3, _: f32) -> Option<Contact> {
            None
        }
    }

    /// Fires one to the north, and gives what it did in so many frames of a sixteenth of a second.
    fn fly(record: &Record, wall: Option<f32>, frames: usize) -> (Option<Projectile>, Vec<Event>) {
        let (rules, mut random) = (Rules::default(), Random::new(1));
        let (mut all, mut events, mut done) = (Projectiles::default(), Vec::new(), Vec::new());
        let mut moment = Moment {
            seconds: 1.0 / 16.0,
            rules: &rules,
            surroundings: &Wall(wall),
            random: &mut random,
            events: &mut events,
        };
        let design = Design::new(Link::new(FormId(1)), record, &Forms::default());
        let key = all.launch(design, &Shot::default(), &mut moment).unwrap();
        assert!(matches!(moment.events[..], [Event::Started(_), Event::Sounded]), "{:?}", moment.events);
        moment.events.clear();
        for _ in 0..frames {
            all.update(&mut moment, |_, event| done.push(event));
        }
        (all.get(key).cloned(), done)
    }

    fn missile(speed: f32, gravity: f32, range: f32) -> Record {
        Record { flags: Record::MISSILE, speed, gravity, range, ..Record::default() }
    }

    #[test]
    fn missiles_fall_while_they_fly() {
        // It stays where it is in the first frame, and falls from the second step on.
        let (projectile, _) = fly(&missile(1_600.0, 1.0, 10_000.0), None, 5);
        let projectile = projectile.unwrap();
        let drop = GRAVITY / 256.0;
        let expected = Vec3::new(0.0, 400.0, -drop * (1.0 + 2.0 + 3.0));
        assert!((projectile.position - expected).length() < 1e-3, "{projectile:?}");
        assert_eq!(projectile.velocity.y, 1_600.0);
    }

    #[test]
    fn missiles_hit_a_wall_once() {
        let (projectile, done) = fly(&missile(1_600.0, 0.0, 10_000.0), Some(250.0), 10);
        assert_eq!(projectile, None);
        let hits: Vec<_> = done
            .iter()
            .filter_map(|event| match event {
                Event::Hit(hit) => Some(hit.impact.contact.point),
                _ => None,
            })
            .collect();
        assert_eq!(hits, [Vec3::new(0.0, 250.0, 0.0)]);
        assert_eq!(done.iter().filter(|&event| *event == Event::Ended).count(), 1);
    }

    /// Lets something start again that has just hit a wall, and gives what it does.
    fn start_again(flags: u32) -> Vec<Event> {
        let record = Record { flags: Record::MISSILE | flags, ..missile(1_600.0, 0.0, 10_000.0) };
        let (projectile, _) = fly(&record, Some(250.0), 4);
        let (mut projectile, mut events) = (projectile.unwrap(), Vec::new());
        projectile.resume(&mut Moment {
            seconds: 0.0,
            rules: &Rules::default(),
            surroundings: &Wall(None),
            random: &mut Random::new(1),
            events: &mut events,
        });
        events
    }

    #[test]
    fn what_was_saved_after_a_hit_stays_there() {
        let start = Event::Started(Start { flashes: false, is_shown: true });
        let lies_around = start_again(Record::CAN_BE_PICKED_UP);
        assert_eq!(lies_around, [start.clone(), Event::Sounded, Event::Dropped(Throw::default())]);
        // The wall has no body to stick in, as the ground of a part of the world that is not there yet.
        assert_eq!(start_again(Record::PINS_LIMBS), [start, Event::Sounded]);
    }

    #[test]
    fn missiles_end_at_their_range() {
        // Three steps of 100 units go past 250.
        let record = missile(1_600.0, 0.0, 250.0);
        assert!(fly(&record, None, 3).1.is_empty());
        assert_eq!(fly(&record, None, 4).1, [Event::Ended]);
    }
}
