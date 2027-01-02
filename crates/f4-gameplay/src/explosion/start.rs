//! How explosions begin.

use f4_core::maths::rotation::{self, AngleOrder};
use f4_forms::{Any, Link, explosion::Explosion as Record, projectile::Projectile as ProjectileRecord};
use f4_world::ReferenceKey;
use glam::{Mat3, Vec3};

use super::{
    Chain, Design, Event, Explosion, Moment, Origin, Owner, PLAYER_SCALE, SHOT_IN_VATS, State, chain::Carried,
};

/// What begins an explosion.
#[derive(Clone, Debug)]
pub struct Spawn {
    /// Where it is.
    pub place: Vec3,
    /// How it is turned. Some are always turned like the world.
    pub rotation: Mat3,
    /// The factor for its size.
    pub scale: f32,
    /// Who causes it.
    pub owner: Option<Owner>,
    /// What explodes, or what was hit by what explodes.
    pub exploded: Option<ReferenceKey>,
    /// Whether what it comes from is the player, or the player fired it.
    pub is_from_player: bool,
    /// Whether what it comes from is a projectile that was hit in V.A.T.S.
    pub is_shot_in_vats: bool,
    /// The weapon that it comes from.
    pub origin: Option<Origin>,
    /// The effect of magic that it comes from.
    pub effect: Option<MagicArea>,
    /// Whether nobody can see it close: it is in no cell, or in one that is far away.
    pub is_distant: bool,
    /// What a chain sends on, and to whom it came first.
    pub chain: Option<Carried>,
}

impl Default for Spawn {
    fn default() -> Self {
        Self {
            place: Vec3::ZERO,
            rotation: Mat3::IDENTITY,
            scale: 1.0,
            owner: None,
            exploded: None,
            is_from_player: false,
            is_shot_in_vats: false,
            origin: None,
            effect: None,
            is_distant: false,
            chain: None,
        }
    }
}

/// An effect of magic that explodes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MagicArea {
    /// How many feet it reaches. At 0, the record of the explosion counts.
    pub feet: i32,
    /// Whether it harms.
    pub is_hostile: bool,
}

/// Something that flies out of an explosion. Whoever caused the explosion is its shooter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thrown {
    /// What.
    pub projectile: Link<Any>,
    /// Where it begins.
    pub origin: Vec3,
    /// The direction: the heading of a compass, in radians.
    pub heading: f32,
    /// How far down it points, in radians.
    pub pitch: f32,
}

impl Explosion {
    /// Lets something explode, and gives what flies out of it at once.
    pub fn new(design: Design, spawn: &Spawn, moment: &mut Moment<'_>) -> (Self, Vec<Thrown>) {
        /// As long as its model does not say how long it takes.
        const USUAL_SECONDS: f32 = 3.0;

        let (mut scale, mut damage_factor) = (spawn.scale, 1.0);
        if spawn.is_from_player || spawn.owner.is_some_and(|owner| owner.is_player) {
            scale = moment.surroundings.ask_player_perks(PLAYER_SCALE, scale);
            if spawn.is_shot_in_vats && moment.surroundings.vats_camera().is_some() {
                damage_factor = moment.surroundings.ask_player_perks(SHOT_IN_VATS, damage_factor);
            }
        }
        let (mut inner_radius, mut outer_radius) = (design.inner_radius * scale, design.outer_radius * scale);
        if let Some(MagicArea { feet, .. }) = spawn.effect.filter(|effect| effect.feet > 0) {
            outer_radius = feet as f32 * moment.rules.explosions.units_per_foot * scale;
            inner_radius = if inner_radius < outer_radius { inner_radius } else { outer_radius };
        }
        let mut state = State::empty();
        state.set(State::SPARES_IMAGE, design.is(Record::IGNORES_IMAGE_SWAP));
        state.set(State::IS_HARMLESS, spawn.effect.is_some_and(|effect| !effect.is_hostile));
        let rotation = if design.is(Record::LIKE_WORLD) { Mat3::IDENTITY } else { spawn.rotation };
        let explosion = Self {
            place: spawn.place,
            rotation,
            owner: spawn.owner,
            exploded: spawn.exploded,
            origin: spawn.origin,
            is_distant: spawn.is_distant,
            age: 0.0,
            seen_for: USUAL_SECONDS,
            heard_until: 0.0,
            reaches_at: 0.0,
            inner_radius,
            outer_radius,
            image_radius: design.image_radius * scale,
            damage_factor,
            damage: None,
            scale,
            frames: 0,
            state,
            is_lit: false,
            has_ended: false,
            surface: [Vec3::ZERO; 2],
            touched: Vec::new(),
            targets: Vec::new(),
            chain: design.is(Record::CHAIN).then(|| Chain::new(&design, spawn, &moment.rules.explosions)),
            design,
        };
        let thrown = explosion.throw(moment);
        if explosion.chain.is_none() {
            explosion.leave_object(moment.events);
        }
        (explosion, thrown)
    }

    /// How its model is turned, and what flies out of it.
    ///
    /// The original takes the three angles of the rotation in one order and turns by them in another. It makes no
    /// difference for an explosion that is turned around one axis.
    pub fn shown_rotation(&self) -> Mat3 {
        rotation::from_angles(AngleOrder::Zxy, rotation::to_angles(AngleOrder::Xyz, &self.rotation))
    }

    /// What flies out of it: in a cone around a direction, each somewhere else in it.
    fn throw(&self, moment: &mut Moment<'_>) -> Vec<Thrown> {
        const QUARTER_TURN: f32 = 90.0;
        const FULL_TURN: f32 = 360.0;

        let Some(projectile) = self.design.projectile else { return Vec::new() };
        let throw = self.design.throw;
        let [side, _, up] = throw.direction;
        let mut middle = self.shown_rotation();
        if up != 0.0 {
            middle *= rotation::from_axis(Vec3::X, -up * QUARTER_TURN.to_radians());
        }
        if side != 0.0 {
            middle *= rotation::from_axis(Vec3::Z, side * QUARTER_TURN.to_radians());
        }
        let shots = (0..throw.count).map(|_| {
            let away = rotation::from_axis(Vec3::X, moment.random.between(0.0, throw.spread.to_radians()));
            let around = rotation::from_axis(Vec3::Y, moment.random.between(0.0, FULL_TURN.to_radians()));
            let angles = rotation::to_angles(AngleOrder::Zxy, &(middle * (around * away)));
            Thrown { projectile, origin: self.place, heading: angles.z, pitch: angles.x }
        });
        shots.collect()
    }

    /// Leaves an object behind, such as a pool of fire.
    fn leave_object(&self, events: &mut Vec<Event>) {
        let Some(object) = self.design.placed else { return };
        let is_permanent = self.design.is(Record::PERMANENT);
        let fades = !is_permanent && !self.is_distant && self.design.fade_delay > 0.0;
        events.push(Event::Placed { object, fades_after: fades.then_some(self.design.fade_delay), is_permanent });
    }
}

/// The record of a projectile that flies out of an explosion.
pub(super) fn projectile_of(link: Link<Any>) -> Link<ProjectileRecord> {
    Link::new(link.id)
}
