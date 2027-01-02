//! How a shot becomes something that flies.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};

use f4_core::{
    maths::{self, AngleOrder, Transform, rotation},
    random::Random,
};
use f4_forms::projectile::Projectile as Record;
use f4_world::ReferenceKey;
use glam::{Mat3, Vec3};

use super::{
    Beam, Charge, Cone, Design, Event, FiredWith, Flames, Flight, Kind, Moment, OnHit, Pinned, Projectile, Start,
    State, Target,
};

/// Everything that is known when one projectile leaves a weapon or a hand.
///
/// A weapon that fires several at once makes a shot for each, with a direction of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    /// Where it starts.
    pub origin: Vec3,
    /// The direction that it starts in: the heading of a compass, in radians.
    pub heading: f32,
    /// How far down it starts, in radians. Up is negative.
    pub pitch: f32,
    /// Who or what fires it.
    pub shooter: Option<Shooter>,
    /// Whom or what it is meant for.
    pub target: Option<Target>,
    /// How strong it is, if the spell, or whatever else fires it, says so. 1 for weapons.
    pub power: f32,
    /// How many others leave the weapon with it, and share its power. 1 if it is alone.
    pub pellets: u8,
    /// How strong the weapon makes it that was charged or fires all that it has loaded. 1 for all others.
    pub charge: f32,
    /// How much it hurts at full power, with all kinds of damage that its weapon does.
    pub damage: f32,
    /// How large it is.
    pub scale: f32,
    /// How many times as fast as its record says it flies, which perks change for grenades.
    pub speed_factor: f32,
    /// The speed of the weapon, if it is a bow.
    pub bow_speed: Option<f32>,
    /// The spell that it carries.
    pub spell: Option<SpellCarried>,
    /// How many feet wide a spell is, or a wall that one makes.
    pub area: i32,
    /// Which hand or voice a spell comes from. Flames and beams of the same one go on, where others begin anew.
    pub source: Option<u32>,
    /// What else is true of it from the start, such as [`State::ALWAYS_HITS`] or [`State::PENETRATES`].
    pub state: State,
    /// Whether one sees its trace.
    pub tracer: Tracer,
    /// Whether it was in the world from the start, such as a mine that the plugins placed.
    pub is_placed: bool,
    /// What fires it.
    pub fired_with: FiredWith,
    /// The thing that is shot, if one can pick it up again. It is kept aside until then.
    pub cargo: Option<ReferenceKey>,
}

/// A spell that flies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpellCarried {
    /// Where it is laid, if it is a mine.
    pub surface: Option<Surface>,
    /// How its effect explodes. If the shot has an area, this takes the place of what the record says.
    pub explosion: Option<Charge>,
}

/// A surface on which somebody lays a mine with a spell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// The direction away from it.
    pub normal: Vec3,
    /// Where the spell comes from.
    pub cast_from: Vec3,
}

/// Who or what fires.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shooter {
    /// The reference.
    pub key: ReferenceKey,
    /// Whether it is somebody, and not a trap.
    pub is_person: bool,
    /// Where they stand, if they stand upright on their feet or ride. Shots also hit what is between that and the
    /// weapon.
    pub stands_at: Option<Vec3>,
    /// Whom they fight or look at. Missiles that seek a target go after them.
    pub seeks: Option<Target>,
}

/// Whether one sees the trace of a shot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tracer {
    /// One of several is chosen by chance. This is for traps.
    #[default]
    ByChance,
    /// It is the turn of this one, as [`next_tracer`] says for people.
    Visible,
    /// It is not.
    Hidden,
}

impl Default for Shot {
    fn default() -> Self {
        Self {
            origin: Vec3::ZERO,
            heading: 0.0,
            pitch: 0.0,
            shooter: None,
            target: None,
            power: 1.0,
            pellets: 1,
            charge: 1.0,
            damage: 0.0,
            scale: 1.0,
            speed_factor: 1.0,
            bow_speed: None,
            spell: None,
            area: 0,
            source: None,
            state: State::empty(),
            tracer: Tracer::default(),
            is_placed: false,
            fired_with: FiredWith::default(),
            cargo: None,
        }
    }
}

impl Shot {
    fn leaves_trace(&self, design: &Design, random: &mut Random) -> bool {
        match self.tracer {
            Tracer::Visible => true,
            Tracer::Hidden => false,
            Tracer::ByChance => design.tracer_interval != 0 && random.unit() <= 1.0 / f32::from(design.tracer_interval),
        }
    }
}

/// Whether the next shot of somebody is one with a trace. `shots` is how many they fired since the last one that was,
/// and counts on.
pub fn next_tracer(shots: &mut u8, design: &Design) -> Tracer {
    let interval = design.tracer_interval;
    if interval == 0 {
        *shots = 0;
        return Tracer::Hidden;
    }
    let shot = shots.wrapping_add(1);
    *shots = shot % interval;
    if shot >= interval { Tracer::Visible } else { Tracer::Hidden }
}

/// The power of a weapon that was charged to `charged`, if it never fires with less than `least`.
pub fn power_of_charge(charged: f32, least: f32) -> f32 {
    if charged > 1.0 {
        1.0
    } else if charged < least {
        least
    } else {
        charged
    }
}

impl Projectile {
    /// Fires a shot. Gives nothing if the record does not say how it moves.
    ///
    /// What happens at once is added to `moment.events`, such as the push that a grenade gets.
    pub fn launch(design: Design, shot: &Shot, moment: &mut Moment<'_>) -> Option<Self> {
        let power = shot.power / f32::from(shot.pellets.max(1)) * shot.charge;
        // The power of a spell counts twice.
        let power = if shot.spell.is_some() { power * shot.power } else { power };
        let mut projectile = Self {
            design,
            kind: Kind::of(&design, shot, moment)?,
            shooter: shot.shooter.map(|shooter| shooter.key),
            is_from_person: shot.shooter.is_some_and(|shooter| shooter.is_person),
            fired_from: shot.shooter.and_then(|shooter| shooter.stands_at),
            casting_source: shot.source,
            is_placed: shot.is_placed,
            target: shot.target,
            position: shot.origin,
            reached: shot.origin,
            heading: shot.heading,
            pitch: shot.pitch,
            velocity: Vec3::ZERO,
            direction: Vec3::ZERO,
            reach: 1.0,
            step: 0.0,
            distance: 0.0,
            range: design.range,
            age: 0.0,
            power,
            speed_factor: shot.speed_factor,
            weapon_factor: 1.0,
            scale: shot.scale,
            damage: shot.damage,
            is_spell: shot.spell.is_some(),
            charge: match shot.spell {
                Some(spell) if shot.area > 0 => spell.explosion,
                _ => design.explosion,
            },
            timer: None,
            blink: 0.0,
            opacity: 1.0,
            impacts: Vec::new(),
            hold: Transform::IDENTITY,
            pinned: Pinned::default(),
            cargo: shot.cargo,
            fired_with: shot.fired_with,
            state: shot.state,
        };
        projectile.state.set(State::TRACER, shot.leaves_trace(&design, moment.random));
        projectile.state.set(State::HAS_NO_MODEL, projectile.has_no_model());
        projectile.enter_physics(moment);
        moment.events.push(Event::Started(Start {
            flashes: design.is(Record::HAS_MUZZLE_LIGHT) && projectile.shooter.is_some(),
            is_shown: !projectile.state.contains(State::HAS_NO_MODEL),
        }));
        projectile.prepare(shot, moment);
        if projectile.makes_sound() {
            moment.events.push(Event::Sounded);
        }
        projectile.reset_velocity();
        Some(projectile)
    }

    /// Whether one does not see it: what is in a pocket, beams without a trace, and cones that hit at once.
    fn has_no_model(&self) -> bool {
        match self.kind {
            Kind::Grenade { .. } => self.state.contains(State::PLANTED),
            Kind::Beam(_) => !self.state.contains(State::TRACER),
            Kind::Cone(_) => self.design.is(Record::HITS_AT_ONCE),
            Kind::Missile(_) | Kind::Arrow(_) | Kind::Flames(_) | Kind::Barrier { .. } => false,
        }
    }

    /// Whether the record's sound goes along with it. One only hears that of beams and flames if their line
    /// [goes by](Event::PassedBy).
    pub(super) fn makes_sound(&self) -> bool {
        matches!(self.kind, Kind::Missile(_) | Kind::Arrow(_) | Kind::Grenade { .. })
    }

    /// Lets the time run until it explodes, unless it waits for somebody to come near.
    pub(super) fn start_timer(&mut self) {
        if !self.design.is(Record::HAS_OTHER_TRIGGER) || self.design.explosion_distance <= 0.0 {
            self.timer = Some(self.design.explosion_time);
        }
    }

    /// Hides the trail of an arrow that is fast enough to have one, until it is away from the bow.
    pub(super) fn hide_trail(&mut self, flight: &Flight) {
        if let Kind::Arrow(_) = self.kind
            && !self.state.contains(State::SETTLED)
            && self.speed() >= flight.trail_speed
        {
            self.state |= State::HIDES_TRAIL;
        }
    }

    /// Does what each kind does in its first instant.
    fn prepare(&mut self, shot: &Shot, moment: &mut Moment<'_>) {
        self.start_timer();
        if self.state.contains(State::PLANTED) {
            self.timer = Some(moment.rules.mines.pocket_time);
        }
        match &self.kind {
            Kind::Missile(_) | Kind::Arrow(_) => {
                self.state |= State::ENDS_WITH_EXPLOSION;
                if self.target.is_none() && self.design.is(Record::SEEKS_TARGET) {
                    self.target = shot.shooter.and_then(|shooter| shooter.seeks);
                }
                if let (Kind::Arrow(_), Some(bow_speed)) = (&self.kind, shot.bow_speed) {
                    self.weapon_factor = moment.rules.bow.speed_from_bow(bow_speed);
                }
                self.hide_trail(&moment.rules.flight);
            }
            Kind::Grenade { .. } => {
                if let Some(surface) = shot.spell.and_then(|spell| spell.surface)
                    && self.design.is_mine()
                {
                    self.lie_on(&surface);
                }
                let explodes_by_hit = self.design.is(Record::EXPLODES) && !self.design.is(Record::HAS_OTHER_TRIGGER);
                self.state |= State::ENDS_WITH_EXPLOSION | State::IS_MOVED_BY_PHYSICS;
                self.state.set(State::EXPLODES_AT_HIT, explodes_by_hit);
                if !self.state.contains(State::PLANTED) {
                    self.throw(moment);
                }
            }
            Kind::Beam(_) => {
                self.state |= State::IS_LINE | State::EXPLODES_AT_HIT;
                let way = self.line_ahead();
                self.kind = Kind::Beam(Beam {
                    asked: Some(way),
                    first_power: shot.power / f32::from(shot.pellets.max(1)),
                    ..Beam::default()
                });
                self.note_stance(moment);
            }
            Kind::Cone(_) => {
                self.state |= State::IS_SILENT;
                if self.design.is(Record::HITS_AT_ONCE) {
                    self.state |= State::IS_LINE | State::EXPLODES_AT_HIT;
                    let way = self.line_ahead();
                    let mut contacts = Vec::new();
                    moment.surroundings.line(self, way, &mut contacts);
                    self.strike(way, &contacts, moment);
                } else {
                    self.state |= State::ENDS_WITH_EXPLOSION;
                }
            }
            Kind::Barrier { .. } => self.pitch = 0.0,
            // The first flames of a shot have no trace, whatever the record says. Those that feed them may.
            Kind::Flames(_) => self.state -= State::TRACER,
        }
    }

    /// Turns a mine so that it lies on a surface. On the ground and below the ceiling, its back is to the caster.
    fn lie_on(&mut self, surface: &Surface) {
        const LEVEL: f32 = 1e-6;

        let up = surface.normal;
        if up.z.abs() < LEVEL {
            self.heading = maths::heading(up).unwrap_or(0.0) + PI;
            self.pitch = -FRAC_PI_2;
            return;
        }
        let is_steep = up.z.abs() < FRAC_1_SQRT_2;
        let back = if is_steep { Vec3::Z } else { self.position - surface.cast_from };
        let sign = if !is_steep && up.z < 0.0 { -1.0 } else { 1.0 };
        let right = maths::direction(back.cross(up)) * sign;
        let turned = Mat3::from_cols(right, up.cross(right), up);
        let angles = rotation::to_angles(AngleOrder::Zxy, &turned);
        self.heading = angles.z;
        self.pitch = angles.x;
    }

    /// Whether a shot only feeds what already burns, instead of beginning anew.
    pub(super) fn is_fed_by(&self, design: &Design, shot: &Shot) -> bool {
        let goes_on = match self.kind {
            Kind::Flames(_) => true,
            Kind::Beam(_) => self.design.is(Record::IS_UPDATED_ALWAYS),
            Kind::Missile(_) | Kind::Arrow(_) | Kind::Grenade { .. } | Kind::Cone(_) | Kind::Barrier { .. } => false,
        };
        goes_on
            && self.design.record == design.record
            && self.shooter == shot.shooter.map(|shooter| shooter.key)
            && (shot.source.is_none() || self.casting_source == shot.source)
    }

    /// Lets it burn on for another shot.
    pub fn feed(&mut self, shot: &Shot, random: &mut Random) {
        /// What each shot says anew.
        const OF_SHOT: State =
            State::SPARES_PEACEFUL.union(State::MISSES_ON_PURPOSE).union(State::PENETRATES).union(State::IGNORES_NEAR);

        self.state = self.state.difference(OF_SHOT) | shot.state.intersection(OF_SHOT);
        self.state.set(State::TRACER, shot.leaves_trace(&self.design, random));
        match &mut self.kind {
            Kind::Flames(flames) => {
                flames.unfed = 0.0;
                self.state -= State::SETTLED;
                self.state |= State::IS_FED;
            }
            Kind::Beam(beam) => {
                beam.has_hurt = false;
                self.age = 0.0;
            }
            _ => {}
        }
        if shot.target.is_some() {
            self.target = shot.target;
        }
    }
}

impl Kind {
    /// The kind that a record asks for. Missiles from bows are arrows.
    fn of(design: &Design, shot: &Shot, moment: &Moment<'_>) -> Option<Self> {
        let on_hit = if design.is(Record::CAN_BE_PICKED_UP) { OnHit::Bounces } else { OnHit::Undecided };
        Some(match design.flags & Record::MOTION {
            Record::MISSILE if shot.bow_speed.is_none() => Self::Missile(on_hit),
            Record::MISSILE | Record::ARROW => Self::Arrow(on_hit),
            Record::GRENADE => Self::Grenade { hits_thrower: false },
            Record::BEAM => Self::Beam(Beam::default()),
            Record::FLAMES => Self::Flames(Flames::default()),
            Record::CONE => {
                let widening = if design.spread > 0.0 { design.spread.to_radians().tan() } else { 0.0 };
                Self::Cone(Cone {
                    origin: shot.origin,
                    widening,
                    first_radius: design.radius,
                    radius: design.radius,
                    ..Cone::default()
                })
            }
            Record::BARRIER => Self::Barrier { width: shot.area as f32 * moment.rules.limits.units_per_foot },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::power_of_charge;

    #[test]
    fn power_stays_in_its_range() {
        assert_eq!([0.1, 0.5, 2.0].map(|charged| power_of_charge(charged, 0.25)), [0.25, 0.5, 1.0]);
    }
}
